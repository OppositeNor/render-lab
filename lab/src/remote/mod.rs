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

use crate::platform::endpoint::{self, Connection, EndpointName, Listener};
use crate::rpc::host::HostKind;
use crate::rpc::hub::ConnId;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender, SyncSender, TrySendError};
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

/// The most lines a client's writer holds; a client that lets more wait is not reading, and is let go.
const QUEUED_LINES: usize = 256;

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

/// A listening endpoint and its clients; stopped when dropped.
pub struct Service {
    name: EndpointName,
    discovery: Option<PathBuf>,
    stopping: Arc<AtomicBool>,
    connections: Connections,
    accept: Option<JoinHandle<()>>,
}

impl Service {
    /// Listens on this process's endpoint, writes its discovery file (removing those of labs that have ended), and
    /// sends every connection's events to `sink`.
    pub fn start(
        host: HostKind,
        package: Option<&str>,
        sink: Sender<(ConnId, Event)>,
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
        sink: Sender<(ConnId, Event)>,
    ) -> std::io::Result<Service> {
        let listener = Listener::bind(&name)?;
        let discovery = match discovery {
            Some((dir, entry)) => Some(discovery::write_in(dir, entry)?),
            None => None,
        };
        let stopping = Arc::new(AtomicBool::new(false));
        let connections: Connections = Arc::default();
        let accept = {
            let (stopping, connections) = (stopping.clone(), connections.clone());
            std::thread::Builder::new()
                .name("render-lab-remote-accept".into())
                .spawn(move || accept_loop(listener, stopping, connections, sink))?
        };
        Ok(Service {
            name,
            discovery,
            stopping,
            connections,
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

    /// Closes every client's connection; the endpoint keeps listening.
    pub fn drop_all(&self) {
        for client in lock(&self.connections).values() {
            client.connection.close();
        }
    }

    /// Stops listening, closes the clients, and removes the discovery file.
    pub fn stop(&mut self) {
        if self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        self.drop_all();
        // The accept thread waits in `accept`: a connection of our own wakes it to see `stopping`.
        if let Ok(waker) = endpoint::connect(&self.name) {
            waker.close();
        }
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        if let Some(path) = self.discovery.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Takes clients until the service stops; the listener (and a Unix socket's file) goes with the thread.
fn accept_loop(
    listener: Listener,
    stopping: Arc<AtomicBool>,
    connections: Connections,
    sink: Sender<(ConnId, Event)>,
) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    loop {
        let accepted = listener.accept();
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        let Ok(connection) = accepted else {
            continue;
        };
        // Another user's client is closed at once, whatever the socket's permissions let through.
        if !connection.peer().is_ok_and(|peer| peer.same_user) {
            log::warn!("remote: refused a connection from another user");
            connection.close();
            continue;
        }
        let conn = ConnId(NEXT.fetch_add(1, Ordering::Relaxed));
        let (out, queued) = mpsc::sync_channel(QUEUED_LINES);
        let writer = {
            let connection = connection.clone();
            std::thread::Builder::new()
                .name(format!("render-lab-remote-{}-out", conn.0))
                .spawn(move || write_loop(connection, queued))
        };
        if writer.is_err() {
            log::warn!("remote: could not start a connection's writer");
            connection.close();
            continue;
        }
        let client = Client {
            connection: connection.clone(),
            out,
        };
        lock(&connections).insert(conn, client);
        if sink.send((conn, Event::Opened)).is_err() {
            return;
        }
        let (connections, sink) = (connections.clone(), sink.clone());
        let started = std::thread::Builder::new()
            .name(format!("render-lab-remote-{}", conn.0))
            .spawn(move || read_loop(conn, connection, connections, sink));
        if started.is_err() {
            log::warn!("remote: could not start a connection's reader");
        }
    }
}

/// Writes a client's queued lines until the service drops its queue or a write fails (the connection is then
/// closed, and its reader sends `Closed`).
fn write_loop(mut connection: Connection, queued: mpsc::Receiver<Out>) {
    while let Ok(out) = queued.recv() {
        let Out::Line(line) = out else {
            connection.close();
            return;
        };
        if writeln!(connection, "{line}")
            .and_then(|_| connection.flush())
            .is_err()
        {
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
    sink: Sender<(ConnId, Event)>,
) {
    let mut reader = BufReader::new(connection.clone());
    let mut buffer = Vec::new();
    loop {
        buffer.clear();
        match reader.read_until(b'\n', &mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buffer)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                if sink.send((conn, Event::Line(line))).is_err() {
                    break;
                }
            }
        }
    }
    lock(&connections).remove(&conn);
    connection.close();
    let _ = sink.send((conn, Event::Closed));
}
