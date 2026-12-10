//! The transport: a reader thread hands newline-delimited lines to the command loop, which alone writes to
//! stdout, applying each request between frames. Job notifications are drained between requests and while the
//! loop waits, so a long job reports progress without a request asking for it.

use super::protocol::{self, RpcError};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::panic::AssertUnwindSafe;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

/// What the server calls: a method's dispatcher, the notifications a job produced, and shutdown.
pub(crate) trait Backend {
    fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, RpcError>;
    /// Lines to write to the client, already JSON-RPC notifications.
    fn drain_notifications(&mut self) -> Vec<String> {
        Vec::new()
    }
    /// The client left: stop any job and let go of the GPU.
    fn shutdown(&mut self) {}
}

enum Incoming {
    Line(String),
    Eof,
}

/// How long the loop waits for a request before it flushes a running job's notifications.
const IDLE: Duration = Duration::from_millis(50);

/// Serves `backend` on `reader`/`writer` until the reader closes.
pub(crate) fn serve<R, W, B>(reader: R, writer: W, mut backend: B) -> anyhow::Result<()>
where
    R: Read + Send + 'static,
    W: Write,
    B: Backend,
{
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("render-lab-rpc-reader".into())
        .spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut buffer = Vec::new();
            loop {
                buffer.clear();
                match reader.read_until(b'\n', &mut buffer) {
                    Ok(0) => {
                        let _ = sender.send(Incoming::Eof);
                        return;
                    }
                    Ok(_) => {
                        let line = String::from_utf8_lossy(&buffer)
                            .trim_end_matches(['\r', '\n'])
                            .to_string();
                        if sender.send(Incoming::Line(line)).is_err() {
                            return;
                        }
                    }
                    Err(_) => {
                        let _ = sender.send(Incoming::Eof);
                        return;
                    }
                }
            }
        })?;
    let mut writer = writer;
    let mut open = true;
    while open {
        match receiver.recv_timeout(IDLE) {
            Ok(Incoming::Line(line)) => open = handle_line(&mut backend, &line, &mut writer),
            Ok(Incoming::Eof) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        for note in backend.drain_notifications() {
            if write_line(&mut writer, &note).is_err() {
                open = false;
                break;
            }
        }
    }
    backend.shutdown();
    Ok(())
}

/// Handles one line; false when the client can no longer be written to.
fn handle_line<B: Backend, W: Write>(backend: &mut B, line: &str, writer: &mut W) -> bool {
    if line.trim().is_empty() {
        return true;
    }
    let call = match protocol::parse(line) {
        Ok(call) => call,
        Err(error) => {
            if !error.answer {
                return true;
            }
            let id = error.id.unwrap_or(Value::Null);
            return write_line(writer, &protocol::error_line(&id, &error.error)).is_ok();
        }
    };
    // A panic inside a method must not take the session down: it is answered as an internal error.
    let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
        backend.call(&call.method, call.params.as_ref())
    }));
    let Some(id) = call.id else {
        // A notification is executed, never answered.
        return true;
    };
    let line = match outcome {
        Ok(Ok(result)) => protocol::result_line(&id, &result),
        Ok(Err(error)) => protocol::error_line(&id, &error),
        Err(panic) => {
            let message = panic_message(&panic);
            let error = RpcError::internal(format!("the method panicked: {message}"));
            protocol::error_line(&id, &error)
        }
    };
    write_line(writer, &line).is_ok()
}

/// A panic payload as text.
fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "unknown panic".into())
}

/// One message, one line, flushed.
fn write_line(writer: &mut impl Write, line: &str) -> std::io::Result<()> {
    writeln!(writer, "{line}")?;
    writer.flush()
}
