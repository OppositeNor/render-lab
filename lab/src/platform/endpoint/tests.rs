use super::*;
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

/// A name no other test uses: this process's id is shared by every test in it.
fn unique_name() -> EndpointName {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    EndpointName::for_pid(test_id(n)).expect("an endpoint name")
}

/// A number in place of a process id, for the `n`th name of this process's tests: `for_pid` then keeps the
/// name as short as a real one (a socket path has a length limit).
pub fn test_id(n: u32) -> u32 {
    let pid = std::process::id();
    0x8000_0000 | ((pid & 0x3_FFFF) << 12) | (n & 0xFFF)
}

/// A listener on a fresh name, and a client connected to it, with the server's side of the connection.
fn connected() -> (Listener, Connection, Connection) {
    let listener = Listener::bind(&unique_name()).expect("a listener");
    let name = listener.name().clone();
    let client = std::thread::spawn(move || connect(&name).expect("a connection"));
    let server = listener.accept().expect("an accepted connection");
    (listener, server, client.join().unwrap())
}

#[test]
fn a_line_goes_both_ways() {
    let (_listener, mut server, client) = connected();
    let mut client_reader = BufReader::new(client.clone());
    let mut client_writer = client;
    writeln!(client_writer, "ping").unwrap();
    let mut line = String::new();
    BufReader::new(server.clone()).read_line(&mut line).unwrap();
    assert_eq!(line, "ping\n");
    writeln!(server, "pong").unwrap();
    line.clear();
    client_reader.read_line(&mut line).unwrap();
    assert_eq!(line, "pong\n");
}

#[test]
fn one_thread_writes_while_another_reads() {
    let (_listener, server, client) = connected();
    // The server's reader blocks first; the writer must still get its lines out.
    let reader = {
        let server = server.clone();
        std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(server).read_line(&mut line).unwrap();
            line
        })
    };
    std::thread::sleep(Duration::from_millis(50));
    let mut writer = server;
    for i in 0..3 {
        writeln!(writer, "note {i}").unwrap();
    }
    let mut client_reader = BufReader::new(client.clone());
    for i in 0..3 {
        let mut line = String::new();
        client_reader.read_line(&mut line).unwrap();
        assert_eq!(line, format!("note {i}\n"));
    }
    let mut client_writer = client;
    writeln!(client_writer, "done").unwrap();
    assert_eq!(reader.join().unwrap(), "done\n");
}

#[test]
fn closing_wakes_a_blocked_reader() {
    let (_listener, server, client) = connected();
    let reader = {
        let server = server.clone();
        std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(server).read_line(&mut line)
        })
    };
    std::thread::sleep(Duration::from_millis(50));
    server.close();
    // The blocked read ends, with nothing read or with an error.
    let read = reader.join().unwrap();
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    drop(client);
}

#[test]
fn a_line_written_before_close_is_delivered() {
    let (_listener, mut server, client) = connected();
    let reader = {
        let client = client.clone();
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(client).read_line(&mut line);
            (read, line)
        })
    };
    // The reader is blocked: a line written just before the close must arrive ahead of the disconnect.
    std::thread::sleep(Duration::from_millis(50));
    writeln!(server, "last").unwrap();
    server.flush().unwrap();
    server.close();
    let (read, line) = reader.join().unwrap();
    assert_eq!(read.unwrap(), 5, "the line before the close arrived");
    assert_eq!(line, "last\n");
    drop(client);
}

#[test]
fn the_peer_is_this_process_and_user() {
    let (_listener, server, _client) = connected();
    let peer = server.peer().expect("the peer");
    assert!(peer.same_user);
    if let Some(pid) = peer.pid {
        assert_eq!(pid, std::process::id());
    }
}

#[cfg(unix)]
#[test]
fn a_client_that_leaves_is_gone_before_what_it_wrote_is_read() {
    let (_listener, server, mut client) = connected();
    writeln!(client, "unread").unwrap();
    assert!(!server.peer_gone(), "a client still there, its line unread");
    drop(client);
    let started = std::time::Instant::now();
    while !server.peer_gone() {
        // Wait for the socket to report the hang-up without reading the queued line.
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "no hang-up after dropping the client"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(unix)]
#[test]
fn a_client_that_stops_writing_is_gone_before_what_it_wrote_is_read() {
    let (_listener, server, mut client) = connected();
    writeln!(client, "last").unwrap();
    assert!(!server.peer_gone());
    let Stream::UdSocket(socket) = &*client.stream;
    socket.inner().shutdown(std::net::Shutdown::Write).unwrap();
    // It sends nothing more: gone on every Unix, its line still unread.
    assert!(server.peer_gone());
    let mut line = String::new();
    BufReader::new(server.clone()).read_line(&mut line).unwrap();
    assert_eq!(line, "last\n");
}

#[cfg(unix)]
#[test]
fn the_socket_is_this_users_only_and_dropping_removes_it() {
    use std::os::unix::fs::PermissionsExt;
    let listener = Listener::bind(&unique_name()).expect("a listener");
    let path = std::path::PathBuf::from(listener.name().as_str());
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "the socket is {mode:o}");
    let folder = std::fs::metadata(path.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(folder & 0o077, 0, "its folder is {folder:o}");
    drop(listener);
    assert!(!path.exists(), "dropping the listener removes the socket");
}

#[cfg(unix)]
#[test]
fn a_stale_socket_file_is_replaced() {
    let name = unique_name();
    imp::prepare(&name).unwrap();
    std::fs::write(name.as_str(), b"").unwrap();
    let listener = Listener::bind(&name).expect("a listener over the stale file");
    let client = connect(listener.name()).expect("a connection");
    drop(client);
}

#[cfg(unix)]
#[test]
fn a_name_fits_a_socket_path() {
    let name = EndpointName::for_pid(u32::MAX).expect("a name");
    assert!(name.as_str().len() <= 100, "{name}");
    assert!(name.as_str().ends_with(&format!("{}.sock", u32::MAX)));
}

#[cfg(windows)]
#[test]
fn a_pipe_name_holds_the_user_and_the_process() {
    let name = EndpointName::for_pid(42).expect("a name");
    assert!(
        name.as_str().starts_with(r"\\.\pipe\render-lab-S-1-"),
        "{name}"
    );
    assert!(name.as_str().contains("-42-"), "{name}");
    assert_ne!(
        name,
        EndpointName::for_pid(42).expect("a name"),
        "a fresh nonce"
    );
}
