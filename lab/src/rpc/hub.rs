//! The hub between the transports and the hosts: calls arrive from any connection (stdin's, or the remote
//! endpoint's) into one queue, run in order on whichever host owns the session (the headless one, or the desktop
//! lab the user watches), and their answers go back to the connection that asked. An answer may wait for the
//! host (`Reply::Later`): the frames a live window draws, a read of its next frame, a scene loading; the hub keeps
//! it and asks the host on each poll whether it is ready.

use super::host::Host;
use super::protocol::{self, Call, RpcError};
use serde_json::Value;
use std::collections::{BTreeSet, VecDeque};
use std::panic::AssertUnwindSafe;
use std::time::{Duration, Instant};

/// What runs the calls: the method table (`backend::Lab`), or a test's own.
pub trait Dispatch {
    fn call(
        &mut self,
        host: &mut dyn Host,
        conn: ConnId,
        method: &str,
        params: Option<&Value>,
    ) -> Result<Reply, RpcError>;
    /// Notification lines to write, each to the connection that started its job (`None`: to every connection).
    fn drain_notifications(&mut self) -> Vec<(Option<ConnId>, String)> {
        Vec::new()
    }
    /// Connections to close once their answers are written (an agent refused its name).
    fn drain_closing(&mut self) -> Vec<ConnId> {
        Vec::new()
    }
    /// `conn` left.
    fn closed(&mut self, _conn: ConnId) {}
    /// The answer of the work `token` names (`Pending::Dispatch`: an animation a call waits for), once it ended.
    fn complete(&mut self, _token: u64) -> Option<Result<Value, RpcError>> {
        None
    }
    /// The call waiting for `token` is gone.
    fn forget(&mut self, _token: u64) {}
    /// Moves what runs on its own (animations) before the calls of a poll.
    fn tick(&mut self, _host: &mut dyn Host) {}
    /// The session ends: stop any job.
    fn shutdown(&mut self) {}
}

/// One client's connection: 0 is stdin's, the remote endpoint's count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ConnId(pub u64);

/// The connection of `render-lab rpc`'s stdin and stdout.
pub const STDIO: ConnId = ConnId(0);

/// A method's answer: now, or once what it waits for has happened.
pub enum Reply {
    Now(Value),
    Later(Pending),
}

/// What an answer waits for.
pub enum Pending {
    /// The host's frame count to reach `until`; the answer is `result` with `frame` set to the count.
    Frames { until: u64, result: Value },
    /// The clock to reach `until`; the answer is `result`.
    Seconds { until: Instant, result: Value },
    /// The host's own work, which it names by `token` (a read of the next frame, a scene loading).
    Host { token: u64 },
    /// The dispatcher's own work, which it names by `token` (an animation ending).
    Dispatch { token: u64 },
}

/// A call whose answer waits.
struct Waiting {
    conn: ConnId,
    id: Option<Value>,
    pending: Pending,
}

/// The queue, the waiting answers, the connections, and the lines to write.
#[derive(Default)]
pub struct Hub {
    queue: VecDeque<(ConnId, Call)>,
    waiting: Vec<Waiting>,
    connections: BTreeSet<ConnId>,
    /// Connections that closed; a buffered `Opened` or line for one of them is ignored.
    closed: BTreeSet<ConnId>,
    /// Every remote connection below this id was disconnected at once (`close_before`), and counts as closed.
    closed_before: Option<ConnId>,
    out: Vec<(ConnId, String)>,
    closing: Vec<ConnId>,
    /// Remote connections refused a name: closed once their answers are written, their later calls dropped.
    refused: BTreeSet<ConnId>,
}

impl Hub {
    pub fn new() -> Hub {
        Hub::default()
    }

    /// A client connected: broadcast notifications reach it from now on.
    pub fn open(&mut self, conn: ConnId) {
        if !self.is_closed(conn) {
            self.connections.insert(conn);
        }
    }

    /// A client left: its queued calls and waiting answers are dropped; nothing it started is cancelled.
    pub fn close(&mut self, conn: ConnId, dispatch: &mut dyn Dispatch, host: &mut dyn Host) {
        let was_open = self.connections.remove(&conn);
        // Closing a connection twice (a disconnect, then its reader's `Closed`) changes nothing.
        if !was_open && self.is_closed(conn) {
            return;
        }
        self.closed.insert(conn);
        dispatch.closed(conn);
        self.closing.retain(|c| *c != conn);
        self.refused.remove(&conn);
        self.queue.retain(|(c, _)| *c != conn);
        self.waiting.retain(|w| {
            let keep = w.conn != conn;
            if !keep {
                forget(&w.pending, dispatch, host);
            }
            keep
        });
        self.out.retain(|(c, _)| *c != conn);
    }

    /// A connection's last event (its reader's `Closed`): it is closed if it is still open, and then forgotten, as
    /// no event of its own comes after this one.
    pub fn ended(&mut self, conn: ConnId, dispatch: &mut dyn Dispatch, host: &mut dyn Host) {
        self.close(conn, dispatch, host);
        self.closed.remove(&conn);
    }

    /// Closes every remote connection below `cutoff`, those open and those whose `Opened` is still buffered: an
    /// event of theirs that arrives later is ignored. Stdin's is not a remote connection and stays.
    pub fn close_before(
        &mut self,
        cutoff: ConnId,
        dispatch: &mut dyn Dispatch,
        host: &mut dyn Host,
    ) {
        for conn in self.ids() {
            if conn != STDIO && conn < cutoff {
                self.close(conn, dispatch, host);
            }
        }
        self.closed_before = self.closed_before.max(Some(cutoff));
        // The cutoff covers the remote connections below it: their own entries go.
        self.closed.retain(|conn| *conn == STDIO || *conn >= cutoff);
    }

    fn is_closed(&self, conn: ConnId) -> bool {
        self.closed.contains(&conn)
            || (conn != STDIO && self.closed_before.is_some_and(|cutoff| conn < cutoff))
    }

    /// How many closed connections it remembers, to ignore their buffered events.
    #[cfg(test)]
    pub(super) fn remembered(&self) -> usize {
        self.closed.len()
    }

    /// The connections open now, by id.
    pub fn ids(&self) -> Vec<ConnId> {
        self.connections.iter().copied().collect()
    }

    /// The connections open now.
    pub fn connections(&self) -> usize {
        self.connections.len()
    }

    /// The calls queued, not yet run.
    pub fn queued(&self) -> usize {
        self.queue.len()
    }

    /// Whether calls are queued or answers wait (a live host polls again soon).
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || !self.waiting.is_empty()
    }

    /// One line from `conn`: a request queued, or a malformed line answered on that connection only.
    pub fn push_line(&mut self, conn: ConnId, line: &str) {
        // A line buffered before its connection's disconnect, or sent after it was refused a name, is dropped.
        if !self.connections.contains(&conn) || self.refused.contains(&conn) {
            return;
        }
        if line.trim().is_empty() {
            return;
        }
        match protocol::parse(line) {
            Ok(call) => self.queue.push_back((conn, call)),
            Err(error) => {
                if error.answer {
                    let id = error.id.unwrap_or(Value::Null);
                    self.out
                        .push((conn, protocol::error_line(&id, &error.error)));
                }
            }
        }
    }

    /// The lines to write, each to its connection, in order.
    pub fn take_out(&mut self) -> Vec<(ConnId, String)> {
        std::mem::take(&mut self.out)
    }

    /// The connections to close after the lines `take_out` gave them are written.
    pub fn take_closing(&mut self) -> Vec<ConnId> {
        std::mem::take(&mut self.closing)
    }

    /// Answers what has become ready, runs queued calls until `budget` is spent (all of them without one), and
    /// routes the jobs' notifications.
    pub fn poll(
        &mut self,
        dispatch: &mut dyn Dispatch,
        host: &mut dyn Host,
        budget: Option<Duration>,
    ) {
        dispatch.tick(host);
        self.complete(dispatch, host);
        let started = Instant::now();
        while let Some((conn, call)) = self.queue.pop_front() {
            self.run(dispatch, host, conn, call);
            self.refuse(dispatch.drain_closing());
            if budget.is_some_and(|budget| started.elapsed() >= budget) {
                break;
            }
        }
        // A call that waits for nothing the host does (a time) may be ready already.
        self.complete(dispatch, host);
        self.refuse(dispatch.drain_closing());
        for (to, line) in dispatch.drain_notifications() {
            match to {
                Some(conn) if self.connections.contains(&conn) => self.out.push((conn, line)),
                Some(_) => {}
                None => {
                    for conn in &self.connections {
                        self.out.push((*conn, line.clone()));
                    }
                }
            }
        }
    }

    /// Closes each of `conns` once its answers are written, and drops the calls it queued after the refusal; the
    /// refusal itself is already among the lines to write. Stdin's connection ends only with stdin, and keeps its calls.
    fn refuse(&mut self, conns: Vec<ConnId>) {
        for conn in conns {
            self.closing.push(conn);
            if conn != STDIO {
                self.refused.insert(conn);
                self.queue.retain(|(c, _)| *c != conn);
            }
        }
    }

    /// Answers every waiting call whose condition holds.
    pub fn complete(&mut self, dispatch: &mut dyn Dispatch, host: &mut dyn Host) {
        let mut still = Vec::new();
        for waiting in std::mem::take(&mut self.waiting) {
            let done = match &waiting.pending {
                Pending::Frames { until, result } => {
                    let frame = host.frame_count();
                    (frame >= *until).then(|| {
                        let mut result = result.clone();
                        result["frame"] = Value::from(frame);
                        Ok(result)
                    })
                }
                Pending::Seconds { until, result } => {
                    (Instant::now() >= *until).then(|| Ok(result.clone()))
                }
                Pending::Host { token } => host.complete(*token),
                Pending::Dispatch { token } => dispatch.complete(*token),
            };
            match done {
                Some(answer) => self.answer(waiting.conn, waiting.id.as_ref(), answer),
                None => still.push(waiting),
            }
        }
        // Answers that arrived while completing (none today) keep their order after the earlier ones.
        still.append(&mut self.waiting);
        self.waiting = still;
    }

    /// Runs one call, answering it now or keeping it until it is ready; a panic is an internal error.
    fn run(&mut self, dispatch: &mut dyn Dispatch, host: &mut dyn Host, conn: ConnId, call: Call) {
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
            dispatch.call(host, conn, &call.method, call.params.as_ref())
        }));
        let answer = match outcome {
            Ok(Ok(Reply::Now(value))) => Ok(value),
            Ok(Ok(Reply::Later(pending))) => {
                self.waiting.push(Waiting {
                    conn,
                    id: call.id,
                    pending,
                });
                return;
            }
            Ok(Err(error)) => Err(error),
            Err(panic) => Err(RpcError::internal(format!(
                "the method panicked: {}",
                panic_message(&panic)
            ))),
        };
        self.answer(conn, call.id.as_ref(), answer);
    }

    /// Writes an answer to `conn`; a notification (no id) is never answered.
    fn answer(&mut self, conn: ConnId, id: Option<&Value>, answer: Result<Value, RpcError>) {
        let Some(id) = id else {
            return;
        };
        let line = match answer {
            Ok(result) => protocol::result_line(id, &result),
            Err(error) => protocol::error_line(id, &error),
        };
        self.out.push((conn, line));
    }

    /// Answers every waiting call with `error` (the host is going away).
    pub fn fail_waiting(
        &mut self,
        error: &RpcError,
        dispatch: &mut dyn Dispatch,
        host: &mut dyn Host,
    ) {
        for waiting in std::mem::take(&mut self.waiting) {
            forget(&waiting.pending, dispatch, host);
            self.answer(waiting.conn, waiting.id.as_ref(), Err(error.clone()));
        }
    }
}

/// Tells whoever names `pending`'s work that no call waits for it any more.
fn forget(pending: &Pending, dispatch: &mut dyn Dispatch, host: &mut dyn Host) {
    match pending {
        Pending::Host { token } => host.forget(*token),
        Pending::Dispatch { token } => dispatch.forget(*token),
        Pending::Frames { .. } | Pending::Seconds { .. } => {}
    }
}

/// A panic payload as text.
pub fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "unknown panic".into())
}
