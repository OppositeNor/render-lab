//! The headless transport: a reader thread hands stdin's newline-delimited lines to the command loop, and with
//! `--listen` the remote endpoint's connections hand theirs too (`crate::remote`); the loop feeds them to one hub,
//! runs them on the headless host, and writes each answer to the connection that asked. Job notifications are
//! routed while the loop waits, so a long job reports progress without a request asking for it. Stdin's end ends
//! the session, whoever else is connected.

use super::host::Host;
use super::hub::{ConnId, Dispatch, Hub, STDIO};
use crate::remote::{Event, Service};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, SyncSender};
use std::time::{Duration, Instant};

/// How long the loop waits for a line before it routes a running job's notifications and checks waiting answers.
const IDLE: Duration = Duration::from_millis(50);
/// How long the loop waits for stdout's writer to drain what is queued once stdin closes.
const WRITER_WAIT: Duration = Duration::from_secs(2);

/// Serves `dispatch` on `host` for stdin (`reader`/`writer`) until the reader closes, and for the remote
/// endpoint's clients when `listen` starts a service on the channel it is given.
pub(crate) fn serve<R, W, D, H>(
    reader: R,
    writer: W,
    mut dispatch: D,
    mut host: H,
    listen: impl FnOnce(SyncSender<(ConnId, Event)>) -> anyhow::Result<Option<Service>>,
) -> anyhow::Result<()>
where
    R: Read + Send + 'static,
    W: Write + Send + 'static,
    D: Dispatch,
    H: Host,
{
    let (sender, receiver) = mpsc::sync_channel(crate::remote::INBOUND);
    let service = listen(sender.clone())?;
    read_stdin(reader, sender)?;
    // Stdout's lines are written by a thread of their own: a parent that pauses reading stdout must not stall
    // the loop and the remote clients' answers with it. The queue has no bound, so the loop never waits for it.
    let (stdout, queued) = mpsc::channel::<String>();
    let writer = std::thread::Builder::new()
        .name("render-lab-rpc-writer".into())
        .spawn(move || stdout_loop(writer, queued))?;
    let mut hub = Hub::new();
    hub.open(STDIO);
    'serve: loop {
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
                Event::Closed => hub.close(conn, &mut dispatch, &mut host),
            }
            hub.poll(&mut dispatch, &mut host, None);
            if !write_out(&mut hub, &stdout, service.as_ref()) {
                break 'serve;
            }
            next = receiver.try_recv().ok();
        }
        hub.poll(&mut dispatch, &mut host, None);
        if !write_out(&mut hub, &stdout, service.as_ref()) {
            break;
        }
    }
    drop(service);
    dispatch.shutdown();
    host.shutdown();
    drop(stdout);
    // What is still queued may be waiting for a parent that is not reading: wait a while, never forever.
    let started = Instant::now();
    while !writer.is_finished() && started.elapsed() < WRITER_WAIT {
        std::thread::sleep(Duration::from_millis(5));
    }
    if writer.is_finished() {
        let _ = writer.join();
    }
    Ok(())
}

/// Writes the hub's lines: stdin's to the stdout queue, the others through the service. False when stdout is gone.
fn write_out(hub: &mut Hub, stdout: &Sender<String>, service: Option<&Service>) -> bool {
    for (conn, line) in hub.take_out() {
        if conn == STDIO {
            if stdout.send(line).is_err() {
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

/// Writes stdout's queued lines in order until the loop drops the queue or stdout fails.
fn stdout_loop(mut writer: impl Write, queued: mpsc::Receiver<String>) {
    for line in queued {
        if write_line(&mut writer, &line).is_err() {
            return;
        }
    }
}

/// Hands stdin's lines to the loop, then `Closed` when it ends.
fn read_stdin<R: Read + Send + 'static>(
    reader: R,
    sender: SyncSender<(ConnId, Event)>,
) -> anyhow::Result<()> {
    std::thread::Builder::new()
        .name("render-lab-rpc-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut buffer = Vec::new();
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
                        if sender.send((STDIO, Event::Line(line))).is_err() {
                            return;
                        }
                    }
                }
            }
        })?;
    Ok(())
}

/// One message, one line, flushed.
fn write_line(writer: &mut impl Write, line: &str) -> std::io::Result<()> {
    writeln!(writer, "{line}")?;
    writer.flush()
}
