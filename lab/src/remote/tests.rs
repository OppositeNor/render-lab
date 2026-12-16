//! The service without a GPU: clients connect, their lines arrive as events on their own connection, answers go
//! back to them, and stopping closes them and removes the discovery file.

use super::*;
use crate::platform::endpoint::{EndpointName, connect};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::Duration;

/// A service on a name of its own, and the events it sends.
fn started(discovery: Option<&std::path::Path>) -> (Service, Receiver<(ConnId, Event)>) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = EndpointName::for_pid(crate::platform::endpoint::tests::test_id(0x800 | n)).unwrap();
    let entry = discovery::Discovered::now(4_000_000 + n, &name, HostKind::Headless, None);
    let (sink, events) = sync_channel(super::INBOUND);
    let service = Service::start_at(name, discovery.map(|dir| (dir, &entry)), sink).unwrap();
    (service, events)
}

fn next(events: &Receiver<(ConnId, Event)>) -> (ConnId, Event) {
    events
        .recv_timeout(Duration::from_secs(5))
        .expect("an event")
}

#[test]
fn each_client_has_its_own_connection_and_answers() {
    let (service, events) = started(None);
    let mut first = connect(service.endpoint()).unwrap();
    let (a, opened) = next(&events);
    assert_eq!(opened, Event::Opened);
    let mut second = connect(service.endpoint()).unwrap();
    let (b, opened) = next(&events);
    assert_eq!(opened, Event::Opened);
    assert_ne!(a, b);
    assert_eq!(service.connections(), 2);
    writeln!(second, "from b").unwrap();
    assert_eq!(next(&events), (b, Event::Line("from b".into())));
    writeln!(first, "from a").unwrap();
    assert_eq!(next(&events), (a, Event::Line("from a".into())));
    service.write(a, "to a");
    service.write(b, "to b");
    let mut line = String::new();
    BufReader::new(first.clone()).read_line(&mut line).unwrap();
    assert_eq!(line, "to a\n");
    line.clear();
    BufReader::new(second.clone()).read_line(&mut line).unwrap();
    assert_eq!(line, "to b\n");
    drop(first);
    assert_eq!(next(&events), (a, Event::Closed));
    drop(second);
    assert_eq!(next(&events), (b, Event::Closed));
}

#[test]
fn dropping_all_closes_every_client() {
    let (service, events) = started(None);
    let client = connect(service.endpoint()).unwrap();
    let (conn, _) = next(&events);
    service.drop_all();
    assert_eq!(next(&events), (conn, Event::Closed));
    let mut line = String::new();
    let read = BufReader::new(client).read_line(&mut line);
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    assert_eq!(service.connections(), 0);
}

#[test]
fn a_client_that_stops_reading_is_let_go_without_blocking_the_writer() {
    let (service, events) = started(None);
    let _client = connect(service.endpoint()).unwrap();
    let (conn, _) = next(&events);
    // Far more than the socket's buffer and the writer's queue hold, never read.
    let line = "x".repeat(64 * 1024);
    let started = std::time::Instant::now();
    for _ in 0..QUEUED_LINES * 2 {
        service.write(conn, &line);
    }
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!(next(&events), (conn, Event::Closed));
}

#[test]
fn stopping_removes_the_discovery_file() {
    let dir = std::env::temp_dir().join(format!("render-lab-service-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (mut service, _events) = started(Some(&dir));
    let path = service.discovery.clone().expect("a discovery file");
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(written["endpoint"], service.endpoint().as_str());
    assert_eq!(written["host"], "headless");
    service.stop();
    assert!(!path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stopping_does_not_wait_for_a_full_inbound_queue() {
    static NEXT: AtomicU32 = AtomicU32::new(0x100);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = EndpointName::for_pid(crate::platform::endpoint::tests::test_id(0xC00 | n)).unwrap();
    // Room for one event only, the first client's `Opened`, left queued: the second's finds the queue full.
    let (sink, events) = sync_channel(1);
    let mut service = Service::start_at(name.clone(), None, sink).unwrap();
    let first = connect(&name).unwrap();
    let second = connect(&name).unwrap();
    let waited = std::time::Instant::now();
    while service.connections() < 2 && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(service.connections(), 2);
    let stopped = std::time::Instant::now();
    service.stop();
    assert!(
        stopped.elapsed() < Duration::from_secs(1),
        "stopping took {:?}",
        stopped.elapsed()
    );
    assert!(connect(&name).is_err(), "the stopped listener is gone");
    // Only the first `Opened` got through; the second was never announced.
    assert_eq!(events.try_recv().map(|(_, event)| event), Ok(Event::Opened));
    drop(first);
    drop(second);
    // The listener was released before `stop` returned: on Unix its socket file is gone and the same name can be
    // listened on at once. A Windows pipe's name lasts while any of its handles is open (a production name is new
    // for every run).
    if cfg!(unix) {
        let mut again = Service::start_at(name, None, sync_channel(1).0).unwrap();
        again.stop();
    }
}

#[test]
fn stopping_writes_the_replies_queued_while_a_reader_waits_for_room() {
    static NEXT: AtomicU32 = AtomicU32::new(0x200);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = EndpointName::for_pid(crate::platform::endpoint::tests::test_id(0xC00 | n)).unwrap();
    // The client's `Opened` fills the queue, so the reader waits with its line when `stop` comes.
    let (sink, _events) = sync_channel(1);
    let mut service = Service::start_at(name.clone(), None, sink).unwrap();
    let mut client = connect(&name).unwrap();
    writeln!(client, "a call").unwrap();
    let waited = std::time::Instant::now();
    while service.connections() < 1 && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(100));
    // Larger than the socket's buffer: the writer is still writing it when `stop` closes the clients.
    let reply = "r".repeat(4 << 20);
    service.write(service.ids()[0], &reply);
    let reading = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        let mut line = String::new();
        let _ = BufReader::new(client).read_line(&mut line);
        line
    });
    service.stop();
    assert_eq!(reading.join().unwrap().len(), reply.len() + 1);
}

#[test]
fn a_client_that_connected_before_a_disconnect_all_is_closed() {
    let (service, _events) = started(None);
    for _ in 0..20 {
        // Waiting to be accepted, being accepted, or registered: each is closed.
        let client = connect(service.endpoint()).unwrap();
        service.drop_all();
        let (sender, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = sender.send(BufReader::new(client).read_line(&mut line).ok());
        });
        let read = ended
            .recv_timeout(Duration::from_secs(5))
            .expect("the client was closed");
        assert!(matches!(read, Some(0) | None), "{read:?}");
    }
}

#[test]
fn a_client_that_connects_after_a_disconnect_all_returns_is_kept() {
    let (service, events) = started(None);
    for _ in 0..20 {
        let (_, cutoff) = service.drop_all();
        let mut client = connect(service.endpoint()).unwrap();
        // The events of the clients before are passed over until this one's `Opened`.
        let conn = loop {
            match next(&events) {
                (conn, Event::Opened) if conn >= cutoff => break conn,
                (conn, event) => assert!(conn < cutoff, "{conn:?} {event:?}"),
            }
        };
        writeln!(client, "still here").unwrap();
        assert_eq!(next(&events), (conn, Event::Line("still here".into())));
    }
}

#[test]
fn a_client_that_leaves_while_its_reader_waits_for_room_is_unregistered() {
    static NEXT: AtomicU32 = AtomicU32::new(0x300);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = EndpointName::for_pid(crate::platform::endpoint::tests::test_id(0xC00 | n)).unwrap();
    // Room for one event: the client's `Opened` is taken, its first line fills the queue, and its reader waits with
    // the second.
    let (sink, events) = sync_channel(1);
    let service = Service::start_at(name.clone(), None, sink).unwrap();
    let mut client = connect(&name).unwrap();
    let (conn, opened) = next(&events);
    assert_eq!(opened, Event::Opened);
    writeln!(client, "first").unwrap();
    writeln!(client, "second").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(service.ids(), vec![conn]);
    drop(client);
    // On Unix the socket says its peer hung up: the reader stops waiting and unregisters it, though nothing has
    // made room. A Windows pipe's server learns it only once it reads on (`Connection::peer_gone`).
    let waited = std::time::Instant::now();
    while cfg!(unix) && !service.ids().is_empty() && waited.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    if cfg!(unix) {
        assert!(service.ids().is_empty(), "the client is still registered");
    }
    assert_eq!(next(&events), (conn, Event::Line("first".into())));
    // Its waiting line was dropped; its `Closed` follows.
    let after = next(&events);
    if cfg!(unix) {
        assert_eq!(after, (conn, Event::Closed));
    }
}
