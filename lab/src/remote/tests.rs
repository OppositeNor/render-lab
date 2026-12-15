//! The service without a GPU: clients connect, their lines arrive as events on their own connection, answers go
//! back to them, and stopping closes them and removes the discovery file.

use super::*;
use crate::platform::endpoint::{EndpointName, connect};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// A service on a name of its own, and the events it sends.
fn started(discovery: Option<&std::path::Path>) -> (Service, Receiver<(ConnId, Event)>) {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = EndpointName::for_pid(std::process::id()).unwrap();
    let name = match name.as_str().strip_suffix(".sock") {
        Some(stem) => EndpointName::parse(&format!("{stem}-service{n}.sock")),
        None => EndpointName::parse(&format!("{name}-service{n}")),
    };
    let entry = discovery::Discovered::now(4_000_000 + n, &name, HostKind::Headless, None);
    let (sink, events) = channel();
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
