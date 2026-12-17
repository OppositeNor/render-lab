//! Unix domain sockets: a 0600 socket in the user's 0700 runtime folder, and the peer's user from the kernel
//! (`SO_PEERCRED` on Linux, `getpeereid`'s credentials on macOS).

use super::Peer;
use interprocess::local_socket::{ListenerOptions, PeerCreds, Stream};
use std::io;
use std::path::{Path, PathBuf};

/// The longest socket path every Unix takes (macOS's `sun_path` holds 104 bytes with its NUL).
const MAX_PATH: usize = 100;

/// The backlog the socket listens with (`listening`); the system may cap it lower. `interprocess` listens with -1,
/// which Linux reads as `net.core.somaxconn`, a setting the user can raise.
const BACKLOG: libc::c_int = libc::SOMAXCONN;

/// The most clients waiting to be accepted: Linux queues one past the backlog, and the BSDs (macOS) up to half as
/// many again.
pub const MOST_WAITING: usize = BACKLOG as usize * 3 / 2 + 1;

pub fn name_for_pid(pid: u32) -> io::Result<String> {
    let file = format!("{pid}.sock");
    let path = crate::platform::dirs::runtime_dir()?.join(&file);
    let path = if path.as_os_str().len() <= MAX_PATH {
        path
    } else {
        // A long runtime folder (macOS's per-user temporary one can be) leaves no room: a short private folder.
        short_dir()?.join(&file)
    };
    path.into_os_string()
        .into_string()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "the socket path is not UTF-8"))
}

/// `/tmp/render-lab-<uid>`, this user's and no one else's.
fn short_dir() -> io::Result<PathBuf> {
    // SAFETY: `geteuid` takes nothing and cannot fail.
    let uid = unsafe { libc::geteuid() };
    let dir = PathBuf::from(format!("/tmp/render-lab-{uid}"));
    crate::platform::dirs::private_dir(&dir)?;
    Ok(dir)
}

/// Makes the socket's folder, private to this user.
pub fn prepare(name: &super::EndpointName) -> io::Result<()> {
    match Path::new(name.as_str()).parent() {
        Some(dir) => crate::platform::dirs::private_dir(dir),
        None => Ok(()),
    }
}

pub fn secure(options: ListenerOptions<'_>) -> io::Result<ListenerOptions<'_>> {
    Ok(options)
}

/// Makes the bound socket 0600. It is set on the path, after binding: macOS cannot `fchmod` a socket, and the
/// folder, 0700, keeps others out until then.
pub fn bound(name: &super::EndpointName) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(name.as_str(), std::fs::Permissions::from_mode(0o600))
}

/// Listens again with `BACKLOG`, so that `MOST_WAITING` bounds the clients waiting whatever the system's setting:
/// `listen` on a socket already listening only changes its backlog.
pub fn listening(listener: &interprocess::local_socket::Listener) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let interprocess::local_socket::Listener::UdSocket(listener) = listener;
    // SAFETY: the descriptor is the listener's own, open while it is borrowed.
    if unsafe { libc::listen(listener.inner().as_raw_fd(), BACKLOG) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Makes an accepted socket blocking: on macOS (and the BSDs) it inherits the listener's non-blocking flag, and a
/// reader would see `WouldBlock` as the client leaving.
pub fn accepted(stream: &Stream) -> io::Result<()> {
    let Stream::UdSocket(socket) = stream;
    socket.inner().set_nonblocking(false)
}

pub fn peer(creds: &PeerCreds) -> io::Result<Peer> {
    // SAFETY: `geteuid` takes nothing and cannot fail.
    let me = unsafe { libc::geteuid() };
    Ok(Peer {
        pid: creds.pid().and_then(|pid| u32::try_from(pid).ok()),
        same_user: creds.euid() == Some(me),
    })
}

/// Writes are already in the socket; nothing to send.
pub fn flush(_stream: &Stream) -> io::Result<()> {
    Ok(())
}

/// Whether the other end closed (or this one did): a socket whose peer is gone polls as hung up, even while what
/// it wrote before is still unread. It is polled for reading: macOS answers a hang-up only then (its poll asks
/// kqueue's read filter, whose end of file is the hang-up), where Linux answers it whatever is asked.
pub fn peer_gone(stream: &Stream) -> bool {
    use std::os::fd::AsRawFd;
    let Stream::UdSocket(socket) = stream;
    let fd = socket.inner().as_raw_fd();
    let mut poll = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one valid `pollfd` for an open descriptor, and no wait.
    if unsafe { libc::poll(&raw mut poll, 1, 0) } <= 0 {
        return false;
    }
    if poll.revents & (libc::POLLHUP | libc::POLLERR) != 0 {
        return true;
    }
    if poll.revents & libc::POLLIN == 0 {
        return false;
    }
    // Readable without a hang-up: the socket is at its end if a peek finds nothing left to read.
    let mut byte = 0u8;
    // SAFETY: one byte of room, a peek that does not wait, on an open descriptor.
    let peeked = unsafe {
        libc::recv(
            fd,
            (&raw mut byte).cast(),
            1,
            libc::MSG_PEEK | libc::MSG_DONTWAIT,
        )
    };
    peeked == 0
}

pub fn close(stream: &Stream) {
    let Stream::UdSocket(socket) = stream;
    let _ = socket.inner().shutdown(std::net::Shutdown::Both);
}
