//! The remote endpoint's service: a lab listens on a local socket (`platform::endpoint`) where agents of the same
//! user connect, and says where in a discovery file (`<runtime dir>/<pid>.json`). An accept thread takes each
//! client, refuses one of another user, and starts a reader thread that hands its lines to whoever polls the hub
//! (`Event`s on a channel); the poller hands the answers back through `Service::write` to the client's writer
//! thread, so a client that stops reading never blocks the poller (its queue fills and it is let go). The service
//! knows nothing of the methods: lines in, lines out.

pub mod caption;
pub mod discovery;
pub mod live;
pub mod tag;

#[cfg(test)]
mod tests;

use crate::platform::endpoint::{Connection, EndpointName, Listener};
use crate::rpc::host::HostKind;
use crate::rpc::hub::ConnId;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// What happened on a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A client connected.
    Opened,
    /// One line it sent, without its newline.
    Line(String),
    /// It left (or was dropped).
    Closed,
}

/// The most events waiting for the poller (from every client): a reader waits while the window catches up.
pub const INBOUND: usize = 1024;

/// The longest line a client sends, in bytes; a longer one closes its connection.
const MOST_LINE: usize = 1 << 20;

/// How long `stop` waits for the accept thread, and for its clients' writers, before it leaves them.
const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The most lines a client's writer holds; a client that lets more wait is not reading, and is let go.
const QUEUED_LINES: usize = 256;

/// How long the accept thread waits, when no client is waiting, before it checks again (and whether the service is
/// stopping).
const ACCEPT_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// How long a sender waiting for room in the inbound queue waits before it tries again.
const ROOM_WAIT: std::time::Duration = std::time::Duration::from_millis(2);

/// The next connection's id: ids only grow, so every connection accepted before a moment has an id below the
/// count then (`drop_all`'s cutoff).
static NEXT_CONN: AtomicU64 = AtomicU64::new(1);

/// What a client's writer does next: write a line, or close the connection after the lines before.
enum Out {
    Line(String),
    Close,
}

/// A connected client: its connection, and the queue its writer thread writes from.
#[derive(Clone)]
struct Client {
    connection: Connection,
    out: SyncSender<Out>,
}

/// The clients, shared by the accept thread, the readers, and the poller.
type Connections = Arc<Mutex<BTreeMap<ConnId, Client>>>;

/// The listener, shared by the accept thread and `drop_all`; the accept thread takes it out when it ends, so a Unix
/// socket's file goes with the thread.
type Shared = Arc<Mutex<Option<Listener>>>;

/// A listening endpoint and its clients; stopped when dropped.
pub struct Service {
    name: EndpointName,
    discovery: Option<PathBuf>,
    stopping: Arc<AtomicBool>,
    /// Bumped by every `drop_all`: a client accepted while it ran is closed rather than announced.
    epoch: Arc<AtomicU64>,
    connections: Connections,
    listener: Shared,
    accept: Option<JoinHandle<()>>,
}

impl Service {
    /// Listens on this process's endpoint, writes its discovery file (removing those of labs that have ended), and
    /// sends every connection's events to `sink`.
    pub fn start(
        host: HostKind,
        package: Option<&str>,
        sink: SyncSender<(ConnId, Event)>,
    ) -> std::io::Result<Service> {
        let pid = std::process::id();
        let name = EndpointName::for_pid(pid)?;
        let dir = crate::platform::dirs::runtime_dir()?;
        discovery::clean_dead();
        let entry = discovery::Discovered::now(pid, &name, host, package);
        Service::start_at(name, Some((&dir, &entry)), sink)
    }

    /// Listens on `name`, writing `discovery`'s entry into its folder when given.
    fn start_at(
        name: EndpointName,
        discovery: Option<(&std::path::Path, &discovery::Discovered)>,
        sink: SyncSender<(ConnId, Event)>,
    ) -> std::io::Result<Service> {
        let listener = Listener::bind(&name)?;
        // `accept` returns `WouldBlock` when no client waits: the accept thread polls, so stopping never depends on
        // a client arriving to wake it.
        listener.set_nonblocking_accept(true)?;
        let discovery = match discovery {
            Some((dir, entry)) => Some(discovery::write_in(dir, entry)?),
            None => None,
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let epoch = Arc::new(AtomicU64::new(0));
        let connections: Connections = Arc::default();
        let listener: Shared = Arc::new(Mutex::new(Some(listener)));
        let accept = {
            let (stopping, connections, epoch, listener) = (
                stopping.clone(),
                connections.clone(),
                epoch.clone(),
                listener.clone(),
            );
            std::thread::Builder::new()
                .name("render-lab-remote-accept".into())
                .spawn(move || accept_loop(&listener, &stopping, &connections, &epoch, &sink))
        };
        // A service that cannot accept does not stay advertised.
        let accept = match accept {
            Ok(accept) => accept,
            Err(e) => {
                if let Some(path) = &discovery {
                    let _ = std::fs::remove_file(path);
                }
                return Err(e);
            }
        };
        Ok(Service {
            name,
            discovery,
            stopping,
            epoch,
            connections,
            listener,
            accept: Some(accept),
        })
    }

    /// Where it listens.
    pub fn endpoint(&self) -> &EndpointName {
        &self.name
    }

    /// Queues `line` for `conn`'s writer, without waiting; a client whose queue is full is closed (its reader
    /// then sends `Closed`).
    pub fn write(&self, conn: ConnId, line: &str) {
        let client = lock(&self.connections).get(&conn).cloned();
        if let Some(client) = client
            && let Err(TrySendError::Full(_)) = client.out.try_send(Out::Line(line.to_string()))
        {
            log::warn!("remote: a client stopped reading its answers; it is let go");
            client.connection.close();
        }
    }

    /// Closes `conn` once the lines queued for it are written (at once when its queue is full).
    pub fn close_after_writes(&self, conn: ConnId) {
        let client = lock(&self.connections).get(&conn).cloned();
        if let Some(client) = client
            && client.out.try_send(Out::Close).is_err()
        {
            client.connection.close();
        }
    }

    /// Closes `conn` now (its reader then sends `Closed`).
    pub fn close(&self, conn: ConnId) {
        if let Some(client) = lock(&self.connections).get(&conn) {
            client.connection.close();
        }
    }

    /// The clients connected now.
    pub fn connections(&self) -> usize {
        lock(&self.connections).len()
    }

    /// Closes every client's connection, and those of the clients waiting to be accepted; the endpoint keeps
    /// listening, and a client that connects after it returns is accepted. Returns the ids, and the cutoff: every
    /// connection accepted before has an id below it, those whose reader already left too, so a poller drops their
    /// buffered events by id.
    pub fn drop_all(&self) -> (Vec<ConnId>, ConnId) {
        // The listener's lock comes first, as no other holder takes it while holding the clients' lock.
        let listener = lock(&self.listener);
        let connections = lock(&self.connections);
        // Bumped under the lock `register` holds: a client registered before is among the ids returned, below the
        // cutoff, and one the accept thread took before the bump is refused.
        self.epoch.fetch_add(1, Ordering::SeqCst);
        let cutoff = ConnId(NEXT_CONN.load(Ordering::SeqCst));
        for client in connections.values() {
            client.connection.close();
        }
        if let Some(listener) = listener.as_ref() {
            drain(listener, &self.stopping);
        }
        (connections.keys().copied().collect(), cutoff)
    }

    /// The clients' connections, by id.
    pub fn ids(&self) -> Vec<ConnId> {
        lock(&self.connections).keys().copied().collect()
    }

    /// Stops listening, closes the clients once the lines queued for them are written, and removes the
    /// discovery file. It waits a while for the accept thread and the writers, never forever.
    pub fn stop(&mut self) {
        if self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Some(path) = self.discovery.take() {
            let _ = std::fs::remove_file(path);
        }
        // The accept thread polls with a short wait and sees `stopping`: joining it releases the listener before
        // `stop` returns (a Unix socket's file is removed then, never a later listener's).
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        // Every client, those accepted while stopping too, is closed after its queued lines.
        for conn in self.ids() {
            self.close_after_writes(conn);
        }
        wait_for(|| lock(&self.connections).is_empty());
        self.drop_all();
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Waits until `done`, or `STOP_WAIT` has passed.
fn wait_for(done: impl Fn() -> bool) {
    let started = std::time::Instant::now();
    while !done() && started.elapsed() < STOP_WAIT {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Takes clients until the service stops; the listener (and a Unix socket's file) goes with the thread.
fn accept_loop(
    listener: &Shared,
    stopping: &Arc<AtomicBool>,
    connections: &Connections,
    epoch: &AtomicU64,
    sink: &SyncSender<(ConnId, Event)>,
) {
    take_clients(listener, stopping, connections, epoch, sink);
    lock(listener).take();
}

/// The accept thread's loop, until the service stops or no one polls any more.
fn take_clients(
    listener: &Shared,
    stopping: &Arc<AtomicBool>,
    connections: &Connections,
    epoch: &AtomicU64,
    sink: &SyncSender<(ConnId, Event)>,
) {
    loop {
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        // The epoch is read under the listener's lock, as `drop_all` bumps it: a client accepted with it connected
        // before any disconnect-all that follows (which `register` then refuses), and after any that came before.
        let (before, accepted) = {
            let listener = lock(listener);
            let Some(listener) = listener.as_ref() else {
                return;
            };
            (epoch.load(Ordering::SeqCst), listener.accept())
        };
        let connection = match accepted {
            Ok(connection) => connection,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(ACCEPT_WAIT);
                continue;
            }
            Err(e) => {
                log::debug!("remote: accept: {e}");
                std::thread::sleep(ACCEPT_WAIT);
                continue;
            }
        };
        if stopping.load(Ordering::SeqCst) {
            connection.close();
            return;
        }
        // Another user's client is closed at once, whatever the socket's permissions let through.
        if !connection.peer().is_ok_and(|peer| peer.same_user) {
            log::warn!("remote: refused a connection from another user");
            connection.close();
            continue;
        }
        let (out, queued) = mpsc::sync_channel(QUEUED_LINES);
        let client = Client {
            connection: connection.clone(),
            out,
        };
        let Some(conn) = register(connections, epoch, before, client) else {
            // Disconnect-all ran while this client was being accepted: it is closed without being announced.
            connection.close();
            continue;
        };
        let writer = {
            let connection = connection.clone();
            std::thread::Builder::new()
                .name(format!("render-lab-remote-{}-out", conn.0))
                .spawn(move || write_loop(connection, queued))
        };
        if writer.is_err() {
            log::warn!("remote: could not start a connection's writer");
            lock(connections).remove(&conn);
            connection.close();
            continue;
        }
        if !send_event(sink, stopping, (conn, Event::Opened), &|| false) {
            // No one polls any more: the client is let go.
            lock(connections).remove(&conn);
            connection.close();
            return;
        }
        if epoch.load(Ordering::SeqCst) != before {
            // Disconnect-all ran after the `Opened` was queued: the poller is told at once, and no reader starts
            // that could queue a call for a client already disconnected.
            lock(connections).remove(&conn);
            connection.close();
            let _ = send_event(sink, stopping, (conn, Event::Closed), &|| false);
            continue;
        }
        let reader = {
            let (connection, connections, sink) =
                (connection.clone(), connections.clone(), sink.clone());
            let stopping = stopping.clone();
            std::thread::Builder::new()
                .name(format!("render-lab-remote-{}", conn.0))
                .spawn(move || read_loop(conn, connection, connections, sink, stopping))
        };
        // Without a reader nothing would notice it leave: it is closed and its registration undone.
        if reader.is_err() {
            log::warn!("remote: could not start a connection's reader");
            lock(connections).remove(&conn);
            connection.close();
            let _ = send_event(sink, stopping, (conn, Event::Closed), &|| false);
        }
    }
}

/// Gives `client` its id and registers it, unless a disconnect-all ran since the accept cycle began (`before`, the
/// epoch then). It holds the lock `drop_all` holds, so a client is either registered first (and among the ids
/// `drop_all` closes, below its cutoff) or refused (its id, never taken, at or above that cutoff).
fn register(
    connections: &Connections,
    epoch: &AtomicU64,
    before: u64,
    client: Client,
) -> Option<ConnId> {
    let mut connections = lock(connections);
    if epoch.load(Ordering::SeqCst) != before {
        return None;
    }
    let conn = ConnId(NEXT_CONN.fetch_add(1, Ordering::SeqCst));
    connections.insert(conn, client);
    Some(conn)
}

/// Accepts and closes the clients waiting on `listener`, until none is, the service stops, or it has closed
/// `Listener::MOST_WAITING`: clients are accepted in the order they came and no more can wait, so every client
/// waiting when it began is closed, and clients that keep arriving never hold it longer.
fn drain(listener: &Listener, stopping: &AtomicBool) {
    for _ in 0..Listener::MOST_WAITING {
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok(connection) = listener.accept() else {
            return;
        };
        connection.close();
    }
}

/// Writes a client's queued lines until the service drops its queue or a write fails (the connection is then
/// closed, and its reader sends `Closed`). It flushes only before a close: on Windows a flush waits until the
/// client has read every line, and closing a pipe discards what it has not.
fn write_loop(mut connection: Connection, queued: mpsc::Receiver<Out>) {
    while let Ok(out) = queued.recv() {
        let Out::Line(line) = out else {
            let _ = connection.flush();
            connection.close();
            return;
        };
        if writeln!(connection, "{line}").is_err() {
            connection.close();
            return;
        }
    }
}

/// Sends a client's lines until it leaves or is closed.
fn read_loop(
    conn: ConnId,
    connection: Connection,
    connections: Connections,
    sink: SyncSender<(ConnId, Event)>,
    stopping: Arc<AtomicBool>,
) {
    let mut reader = BufReader::new(connection.clone());
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        // A line is read up to `MOST_LINE` bytes: one that runs past it closes the connection.
        let limit = u64::try_from(MOST_LINE + 1).unwrap_or(u64::MAX);
        match (&mut reader).take(limit).read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) if buffer.len() > MOST_LINE => {
                log::warn!("remote: a client sent a line over {MOST_LINE} bytes; it is closed");
                break;
            }
            Ok(_) => {
                let line = String::from_utf8_lossy(&buffer)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                let left = || connection.peer_gone();
                if !send_event(&sink, &stopping, (conn, Event::Line(line)), &left) {
                    // While stopping, the line is dropped and the connection read on until `stop` closes it after
                    // the replies queued for it; with no one polling, or the client gone while its line waited for
                    // room, the client is let go now.
                    if stopping.load(Ordering::SeqCst) {
                        continue;
                    }
                    break;
                }
            }
        }
    }
    lock(&connections).remove(&conn);
    connection.close();
    let _ = send_event(&sink, &stopping, (conn, Event::Closed), &|| false);
}

/// Hands `event` to the poller, waiting while the inbound queue is full; false once the service is stopping, no
/// one polls any more, or (while it waits) `left` says its client is gone. A full queue never holds up stopping,
/// and a client that leaves while its line waits is unregistered at once, so the poller closes it.
fn send_event(
    sink: &SyncSender<(ConnId, Event)>,
    stopping: &AtomicBool,
    mut event: (ConnId, Event),
    left: &dyn Fn() -> bool,
) -> bool {
    loop {
        if stopping.load(Ordering::SeqCst) {
            return false;
        }
        match sink.try_send(event) {
            Ok(()) => return true,
            Err(TrySendError::Full(returned)) => {
                if left() {
                    return false;
                }
                event = returned;
                std::thread::sleep(ROOM_WAIT);
            }
            Err(TrySendError::Disconnected(_)) => return false,
        }
    }
}
