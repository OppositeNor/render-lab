//! The remote endpoint's transport: a local socket other processes of the same user connect to, a Unix domain
//! socket on Linux and macOS (mode 0600, inside a 0700 folder) and a named pipe on Windows (a security descriptor
//! that admits only this user, remote clients refused, a new instance per connection). It wraps the `interprocess`
//! crate, which nothing else in the lab names, so it could be replaced without touching `remote/` or `rpc/`.
//!
//! A connection is read in one thread while another writes to it (`Connection` is a shared handle to one stream);
//! its peer's process and user are asked of the operating system, and a connection from another user is refused
//! even where the socket's permissions were bypassed.

use interprocess::local_socket::prelude::*;
use interprocess::local_socket::{
    GenericFilePath, ListenerNonblockingMode, ListenerOptions, Stream,
};
use std::io::{self, Read, Write};
use std::sync::Arc;

#[cfg(unix)]
#[path = "endpoint/unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "endpoint/windows.rs"]
mod imp;

/// Where an endpoint listens, as `connect` takes it: a socket's path on Unix, `\\.\pipe\…` on Windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndpointName(String);

impl EndpointName {
    /// The name of process `pid`'s endpoint: `<runtime dir>/<pid>.sock` (a short folder in the system's temporary
    /// one when that path is too long for a socket), or `\\.\pipe\render-lab-<user's SID>-<pid>-<nonce>`.
    pub fn for_pid(pid: u32) -> io::Result<EndpointName> {
        imp::name_for_pid(pid).map(EndpointName)
    }

    /// A name as `Display` writes it (a discovery file's `endpoint`).
    pub fn parse(text: &str) -> EndpointName {
        EndpointName(text.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for EndpointName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A listening endpoint. Dropping it stops listening (and removes a Unix socket's file).
pub struct Listener {
    inner: interprocess::local_socket::Listener,
    name: EndpointName,
}

impl Listener {
    /// Listens on `name`, readable and writable by this user only. A socket file left at the name by a process
    /// that has ended (the name holds this process's id) is replaced.
    pub fn bind(name: &EndpointName) -> io::Result<Listener> {
        imp::prepare(name)?;
        let options = ListenerOptions::new()
            .name(name.0.as_str().to_fs_name::<GenericFilePath>()?)
            .try_overwrite(true);
        let inner = imp::secure(options)?.create_sync()?;
        imp::listening(&inner)?;
        imp::bound(name)?;
        Ok(Listener {
            inner,
            name: name.clone(),
        })
    }

    /// Waits for the next client (or, with `set_nonblocking_accept`, returns `WouldBlock`). The connection reads
    /// and writes blocking, whatever the listener's mode.
    pub fn accept(&self) -> io::Result<Connection> {
        let stream = self.inner.accept()?;
        imp::accepted(&stream)?;
        Ok(Connection::new(stream))
    }

    /// The most clients that can wait to be accepted at once: accepting this many (in the order they came) reaches
    /// every client that was waiting before.
    pub const MOST_WAITING: usize = imp::MOST_WAITING;

    /// Makes `accept` return `WouldBlock` when no client is waiting, so a caller can poll and stop promptly.
    pub fn set_nonblocking_accept(&self, on: bool) -> io::Result<()> {
        let mode = if on {
            ListenerNonblockingMode::Accept
        } else {
            ListenerNonblockingMode::Neither
        };
        self.inner.set_nonblocking(mode)
    }

    /// The name it listens on.
    pub fn name(&self) -> &EndpointName {
        &self.name
    }
}

/// Connects to the endpoint `name` (the tests', and a Rust client's).
pub fn connect(name: &EndpointName) -> io::Result<Connection> {
    Ok(Connection::new(Stream::connect(
        name.0.as_str().to_fs_name::<GenericFilePath>()?,
    )?))
}

/// The process at the other end of a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    /// Its process id, where the platform tells it.
    pub pid: Option<u32>,
    /// Whether it runs as this process's user.
    pub same_user: bool,
}

/// One client's connection: a shared handle, so a clone reads in one thread while another writes.
#[derive(Clone)]
pub struct Connection {
    stream: Arc<Stream>,
}

impl Connection {
    fn new(stream: Stream) -> Connection {
        Connection {
            stream: Arc::new(stream),
        }
    }

    /// The process at the other end, and whether it is this user's.
    pub fn peer(&self) -> io::Result<Peer> {
        let creds = self.stream.peer_creds()?;
        imp::peer(&creds)
    }

    /// Whether the client is known to have closed its end or shut down its writing (it sends nothing more), before
    /// what it sent last is read: on Unix, where the socket says so; never on Windows, where a pipe's server learns
    /// it only after reading.
    pub fn peer_gone(&self) -> bool {
        imp::peer_gone(&self.stream)
    }

    /// Ends the connection for every clone: a read blocked in another thread returns, and the client sees it
    /// closed.
    pub fn close(&self) {
        imp::close(&self.stream);
    }
}

impl Read for Connection {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.stream).read(buf)
    }
}

impl Write for Connection {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.stream).write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        imp::flush(&self.stream)
    }
}

#[cfg(test)]
pub(crate) mod tests;
