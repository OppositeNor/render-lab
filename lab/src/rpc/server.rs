//! The headless transport: a reader thread hands stdin's newline-delimited lines to the command loop, and with
//! `--listen` the remote endpoint's connections hand theirs too (`crate::remote`); the loop feeds them to one hub,
//! runs them on the headless host, and writes each answer to the connection that asked. Job notifications are
//! routed while the loop waits, so a long job reports progress without a request asking for it. Stdin's end ends
//! the session, whoever else is connected.

use super::host::Context;
use super::hub::{ConnId, Dispatch, Hub, STDIO};
use crate::remote::{Event, Service};
use crate::viewer::{Controller, Runtime};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

/// How long the loop waits for a line before it routes a running job's notifications and checks waiting answers.
const IDLE: Duration = Duration::from_millis(50);
/// How long the loop waits for stdout's writer to drain what is queued once stdin closes, when remote clients
/// are served too; plain stdio waits while the writer makes progress, and this long without any.
const WRITER_WAIT: Duration = Duration::from_secs(2);
/// The most bytes of answers waiting for stdout before the next is held (with the answer that crosses it): past it,
/// a session that also serves remote clients ends rather than wait for a parent that does not read, and a plain
/// stdio session waits.
const STDOUT_HELD: usize = 64 << 20;
/// Stdin's next line waits while more than this waits for stdout, so a parent that sends without reading does
/// not pile up answers.
pub(super) const STDIN_HOLD: usize = 8 << 20;

/// Stdout's queue, its writer thread, and the bytes waiting in it.
struct Stdout {
    queue: Sender<String>,
    waiting: Arc<AtomicUsize>,
    gone: Arc<AtomicBool>,
    /// The bytes written to stdout so far: whether the writer still makes progress.
    written: Arc<AtomicUsize>,
    writer: std::thread::JoinHandle<()>,
}

impl Stdout {
    fn start(writer: impl Write + Send + 'static) -> std::io::Result<Stdout> {
        let (queue, queued) = mpsc::channel::<String>();
        let waiting = Arc::new(AtomicUsize::new(0));
        let gone = Arc::new(AtomicBool::new(false));
        let written = Arc::new(AtomicUsize::new(0));
        let writer = {
            let (waiting, gone) = (waiting.clone(), gone.clone());
            let writer = Counted {
                inner: writer,
                written: written.clone(),
            };
            std::thread::Builder::new()
                .name("render-lab-rpc-writer".into())
                .spawn(move || {
                    stdout_loop(writer, queued, &waiting);
                    gone.store(true, Ordering::SeqCst);
                })?
        };
        Ok(Stdout {
            queue,
            waiting,
            gone,
            written,
            writer,
        })
    }

    /// Queues `line`; false when stdout is gone, or when `wait` is false and the queue is full. A line is queued
    /// while what waits is within the bound, so at most `STDOUT_HELD` and one answer wait, and an answer longer
    /// than the bound (a large raw frame) still goes.
    fn send(&self, line: String, wait: bool) -> bool {
        while self.waiting.load(Ordering::SeqCst) > STDOUT_HELD {
            // A full queue holds up a plain stdio session only; with remote clients the session ends.
            if !wait || self.gone.load(Ordering::SeqCst) {
                log::error!("rpc: stdout's reader stopped reading; the session ends");
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.waiting.fetch_add(line.len(), Ordering::SeqCst);
        self.queue.send(line).is_ok()
    }

    /// Ends the queue and waits for what it holds to be written: at most `WRITER_WAIT` in all when `bounded` (remote
    /// clients are served), else while the writer makes progress, giving up after `WRITER_WAIT` without any (a
    /// parent that closed stdin and never reads stdout must not keep the process alive).
    fn finish(self, bounded: bool) {
        drop(self.queue);
        let started = Instant::now();
        let (mut progress, mut written) = (Instant::now(), self.written.load(Ordering::SeqCst));
        while !self.writer.is_finished() {
            // What is still queued may wait for a parent that is not reading: a while, never forever.
            let now = self.written.load(Ordering::SeqCst);
            if now != written {
                (progress, written) = (Instant::now(), now);
            }
            let since = if bounded {
                started
            } else {
                progress
            };
            if since.elapsed() >= WRITER_WAIT {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if self.writer.is_finished() {
            let _ = self.writer.join();
        }
    }
}

/// Serves `dispatch` on `runtime` for stdin (`reader`/`writer`) until the reader closes, and for the remote
/// endpoint's clients when `listen` starts a service on the channel it is given.
pub(crate) fn serve<R, W, D>(
    reader: R,
    writer: W,
    dispatch: D,
    runtime: &mut Runtime,
    listen: impl FnOnce(SyncSender<(ConnId, Event)>) -> anyhow::Result<Option<Service>>,
) -> anyhow::Result<()>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
    D: Dispatch,
{
    let (sender, receiver) = mpsc::sync_channel(crate::remote::INBOUND);
    let service = listen(sender.clone())?;
    // Stdout's lines are written by a thread of their own: a parent that pauses reading stdout must not stall
    // the loop and the remote clients' answers with it.
    let stdout = Stdout::start(writer)?;
    let hold = Hold {
        waiting: stdout.waiting.clone(),
        gone: stdout.gone.clone(),
        listening: service.is_some(),
    };
    read_stdin(reader, sender, hold)?;
    let mut controller = Controller::new(dispatch);
    let Controller {
        hub, lab: dispatch, ..
    } = &mut controller;
    let mut host = Context::stepped(runtime);
    hub.open(STDIO);
    'serve: loop {
        // Stdout's writer failed (its reader closed): nothing more can be answered on stdin's connection.
        if stdout.gone.load(Ordering::SeqCst) {
            log::error!("rpc: stdout closed; the session ends");
            break;
        }
        let mut next = match receiver.recv_timeout(IDLE) {
            Ok(event) => Some(event),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // One line is run before the next is read, as a client that waits for each answer expects.
        while let Some((conn, event)) = next.take() {
            match event {
                Event::Opened => hub.open(conn),
                Event::Line(line) => hub.push_line(conn, &line),
                Event::Closed if conn == STDIO => break 'serve,
                Event::Closed => hub.ended(conn, dispatch, &mut host),
            }
            hub.poll(dispatch, &mut host, None);
            if !write_out(hub, &stdout, service.as_ref()) {
                break 'serve;
            }
            next = receiver.try_recv().ok();
        }
        hub.poll(dispatch, &mut host, None);
        if !write_out(hub, &stdout, service.as_ref()) {
            break;
        }
    }
    let listening = service.is_some();
    drop(service);
    dispatch.shutdown();
    runtime.shutdown();
    stdout.finish(listening);
    Ok(())
}

/// Writes the hub's lines: stdin's to the stdout queue, the others through the service. False when stdout is gone.
fn write_out(hub: &mut Hub, stdout: &Stdout, service: Option<&Service>) -> bool {
    for (conn, line) in hub.take_out() {
        if conn == STDIO {
            if !stdout.send(line, service.is_none()) {
                return false;
            }
        } else if let Some(service) = service {
            service.write(conn, &line);
        }
    }
    // An agent refused its name leaves once its answer is written.
    if let Some(service) = service {
        for conn in hub.take_closing() {
            service.close_after_writes(conn);
        }
    }
    true
}

/// A writer that counts the bytes it has written.
struct Counted<W> {
    inner: W,
    written: Arc<AtomicUsize>,
}

impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written.fetch_add(n, Ordering::SeqCst);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Writes stdout's queued lines in order until the loop drops the queue or stdout fails.
fn stdout_loop(mut writer: impl Write, queued: mpsc::Receiver<String>, waiting: &AtomicUsize) {
    for line in queued {
        if write_line(&mut writer, &line).is_err() {
            return;
        }
        waiting.fetch_sub(line.len(), Ordering::SeqCst);
    }
}

/// How stdin's next line waits for stdout: the bytes waiting there, whether its writer is gone, and whether remote
/// clients are served too (a listening session holds a line at most `HOLD_WAIT`, so stdin's end is still seen).
struct Hold {
    waiting: Arc<AtomicUsize>,
    gone: Arc<AtomicBool>,
    listening: bool,
}

/// The longest a listening session holds stdin's next line for stdout; past it the line goes on (and stdout's own
/// bound ends a session whose parent never reads).
const HOLD_WAIT: Duration = Duration::from_secs(2);

/// Hands stdin's lines to the loop, then `Closed` when it ends; each line waits while stdout holds more than
/// `STDIN_HOLD` bytes.
fn read_stdin<R: Read + Send + 'static>(
    reader: R,
    sender: SyncSender<(ConnId, Event)>,
    hold: Hold,
) -> anyhow::Result<()> {
    let Hold {
        waiting,
        gone,
        listening,
    } = hold;
    std::thread::Builder::new()
        .name("render-lab-rpc-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut buffer = Vec::new();
            // When the hold began, kept across lines while stdout stays full: a listening session's lines wait
            // `HOLD_WAIT` in all, not each.
            let mut held: Option<Instant> = None;
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) | Err(_) => {
                        let _ = sender.send((STDIO, Event::Closed));
                        return;
                    }
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buffer)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();
                        if !wait_for_room(&waiting, &gone, listening, &mut held) {
                            // Stdout's writer is gone: nothing will be answered, so the session ends.
                            let _ = sender.send((STDIO, Event::Closed));
                            return;
                        }
                        if sender.send((STDIO, Event::Line(line))).is_err() {
                            return;
                        }
                    }
                }
            }
        })?;
    Ok(())
}

/// Waits while stdout holds more than `STDIN_HOLD` bytes; a listening session waits until `HOLD_WAIT` after `held`,
/// the hold's start, which stays set while stdout stays full. False when stdout's writer is gone.
pub(super) fn wait_for_room(
    waiting: &AtomicUsize,
    gone: &AtomicBool,
    listening: bool,
    held: &mut Option<Instant>,
) -> bool {
    while waiting.load(Ordering::SeqCst) > STDIN_HOLD {
        if gone.load(Ordering::SeqCst) {
            return false;
        }
        let since = *held.get_or_insert_with(Instant::now);
        if listening && since.elapsed() > HOLD_WAIT {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    *held = None;
    true
}

/// One message, one line, flushed.
fn write_line(writer: &mut impl Write, line: &str) -> std::io::Result<()> {
    writeln!(writer, "{line}")?;
    writer.flush()
}
