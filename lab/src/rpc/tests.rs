//! The protocol, the method table, and the transport, without a GPU.

use super::host::{Host, HostKind, OpenRequest, ReadRequest};
use super::hub::{ConnId, Dispatch, Hub, Pending, Reply, STDIO};
use super::methods;
use super::protocol::{self, RpcError, code};
use super::server::serve;
use crate::viewer::App;
use crate::viewer::session::SessionError;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn parses_a_request_and_keeps_its_id() {
    let call = protocol::parse(r#"{"jsonrpc":"2.0","id":7,"method":"values.list","params":{}}"#)
        .expect("a request");
    assert_eq!(call.id, Some(json!(7)));
    assert_eq!(call.method, "values.list");
    assert_eq!(call.params, Some(json!({})));
    let call =
        protocol::parse(r#"{"jsonrpc":"2.0","id":"a","method":"describe"}"#).expect("a request");
    assert_eq!(call.id, Some(json!("a")));
    assert_eq!(call.params, None);
}

#[test]
fn a_request_without_an_id_is_a_notification() {
    let call = protocol::parse(r#"{"jsonrpc":"2.0","method":"describe"}"#).expect("a notification");
    assert_eq!(call.id, None);
}

#[test]
fn malformed_lines_are_parse_errors() {
    let error = protocol::parse("not json").expect_err("not JSON");
    assert_eq!(error.error.code, code::PARSE);
    assert_eq!(error.id, None);
    let error = protocol::parse("[{}]").expect_err("a batch");
    assert_eq!(error.error.code, code::INVALID_REQUEST);
    assert_eq!(error.id, None);
}

#[test]
fn invalid_requests_name_the_id_they_can() {
    let error = protocol::parse(r#"{"id":3,"method":"x"}"#).expect_err("no jsonrpc");
    assert_eq!(error.error.code, code::INVALID_REQUEST);
    assert_eq!(error.id, Some(json!(3)));
    let error = protocol::parse(r#"{"jsonrpc":"2.0","id":4,"method":"x","params":[1]}"#)
        .expect_err("array params");
    assert_eq!(error.error.code, code::INVALID_PARAMS);
    assert_eq!(error.id, Some(json!(4)));
    assert!(error.answer);
    // The same parameters on a notification are not answered.
    let error = protocol::parse(r#"{"jsonrpc":"2.0","method":"describe","params":[]}"#)
        .expect_err("array params");
    assert!(!error.answer);
    let error =
        protocol::parse(r#"{"jsonrpc":"2.0","id":{"a":1},"method":"x"}"#).expect_err("bad id");
    assert_eq!(error.error.code, code::INVALID_REQUEST);
}

#[test]
fn a_method_with_no_parameters_takes_an_empty_object() {
    assert!(protocol::empty_params(None).is_ok());
    assert!(protocol::empty_params(Some(&json!({}))).is_ok());
    assert!(protocol::empty_params(Some(&json!({"x": 1}))).is_err());
    assert!(protocol::empty_params(Some(&json!([]))).is_err());
}

#[test]
fn describe_lists_every_method_with_a_schema() {
    let describe = methods::describe_value(&FakeHost::default());
    let listed = describe["methods"].as_array().expect("methods");
    assert_eq!(listed.len(), methods::METHODS.len());
    let mut names = Vec::new();
    for method in methods::METHODS {
        assert!(!method.description.is_empty(), "{}", method.name);
        let json = listed
            .iter()
            .find(|m| m["name"] == method.name)
            .unwrap_or_else(|| panic!("{} is listed", method.name));
        assert_eq!(json["params"]["type"], "object", "{}", method.name);
        assert!(
            matches!(json["result"]["type"].as_str(), Some("object" | "array")),
            "{}",
            method.name
        );
        assert!(methods::find(method.name).is_some());
        names.push(method.name);
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(
        names.len(),
        methods::METHODS.len(),
        "method names are unique"
    );
    assert!(methods::find("no.such.method").is_none());
}

#[test]
fn describe_has_the_codes_and_the_protocol() {
    let describe = methods::describe_value(&FakeHost::default());
    assert_eq!(describe["protocol"], "jsonrpc-2.0");
    let errors = describe["errors"].as_array().expect("errors");
    assert!(errors.iter().any(|e| e["code"] == code::APP_UNKNOWN_VALUE));
    assert!(errors.iter().any(|e| e["code"] == code::PARSE));
}

/// A host with an optional viewer: it counts frames, and finishes the work it was given a token for when told to.
#[derive(Default)]
struct FakeHost {
    viewer: Option<Box<App>>,
    frames: u64,
    ready: BTreeSet<u64>,
    forgotten: Vec<u64>,
    shut_down: Arc<AtomicBool>,
}

impl Host for FakeHost {
    fn kind(&self) -> HostKind {
        HostKind::Headless
    }
    fn unavailable(&self, method: &str) -> Option<&'static str> {
        (method == "selftest").then_some("is not offered by this fake")
    }
    fn investigation(&self) -> Option<&'static dyn crate::investigation::Investigation> {
        self.viewer
            .as_ref()
            .map(|_| crate::investigation::current())
    }
    fn package(&self) -> Option<&'static str> {
        None
    }
    fn frame_count(&self) -> u64 {
        self.frames
    }
    fn app(&mut self) -> Result<&mut App, SessionError> {
        self.viewer.as_deref_mut().ok_or(SessionError::NotOpen)
    }
    fn open(&mut self, _: OpenRequest) -> Result<Reply, RpcError> {
        Err(RpcError::internal("no"))
    }
    fn step(&mut self, frames: u32) -> Result<Reply, RpcError> {
        Ok(Reply::Later(Pending::Frames {
            until: self.frames + u64::from(frames),
            result: json!({"rendered": frames}),
        }))
    }
    fn wait_frames(&mut self, frames: u32, result: Value) -> Result<Reply, RpcError> {
        Ok(Reply::Later(Pending::Frames {
            until: self.frames + u64::from(frames),
            result,
        }))
    }
    fn read(&mut self, _: ReadRequest) -> Result<Reply, RpcError> {
        Err(RpcError::internal("no"))
    }
    fn reload(&mut self) -> Result<Reply, RpcError> {
        Err(RpcError::internal("no"))
    }
    fn complete(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        self.ready
            .remove(&token)
            .then(|| Ok(json!({"token": token})))
    }
    fn forget(&mut self, token: u64) {
        self.forgotten.push(token);
    }
    fn shutdown(&mut self) {
        self.shut_down.store(true, Ordering::SeqCst);
    }
}

/// A dispatcher of a few synthetic methods: it echoes, fails, panics, queues notifications (to the caller, or to
/// everyone), waits for the host, and spends time.
#[derive(Default)]
struct Mock {
    notes: Vec<(Option<ConnId>, String)>,
    shut_down: Arc<AtomicBool>,
    refused: Vec<ConnId>,
}

impl Dispatch for Mock {
    fn call(
        &mut self,
        host: &mut dyn Host,
        conn: ConnId,
        method: &str,
        params: Option<&Value>,
    ) -> Result<Reply, RpcError> {
        let note = |text: &str| protocol::notification_line("job.progress", &json!({"line": text}));
        match method {
            "echo" => Ok(Reply::Now(params.cloned().unwrap_or(Value::Null))),
            "fail" => Err(RpcError::app(
                code::APP_UNKNOWN_VALUE,
                "unknown-value",
                "no value `x`",
                json!({"key": "x"}),
            )),
            "note" => {
                self.notes.push((Some(conn), note("working")));
                Ok(Reply::Now(Value::Null))
            }
            "broadcast" => {
                self.notes.push((None, note("everyone")));
                Ok(Reply::Now(Value::Null))
            }
            "later" => {
                let token = params.and_then(|p| p["token"].as_u64()).unwrap_or(1);
                Ok(Reply::Later(Pending::Host { token }))
            }
            "step" => host.step(2),
            "slow" => {
                std::thread::sleep(Duration::from_millis(30));
                Ok(Reply::Now(json!("slow")))
            }
            "boom" => panic!("a broken method"),
            "refuse" => {
                self.refused.push(conn);
                Err(RpcError::app(
                    code::APP_NAME_TAKEN,
                    "name-taken",
                    "taken",
                    json!({}),
                ))
            }
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    fn drain_notifications(&mut self) -> Vec<(Option<ConnId>, String)> {
        std::mem::take(&mut self.notes)
    }

    fn drain_closing(&mut self) -> Vec<ConnId> {
        std::mem::take(&mut self.refused)
    }

    fn shutdown(&mut self) {
        self.shut_down.store(true, Ordering::SeqCst);
    }
}

fn request(id: u64, method: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": method}).to_string()
}

/// A writer the test reads after `serve` returns, since `serve` moves its writer into the stdout thread.
#[derive(Clone, Default)]
struct SharedOutput(Arc<Mutex<Vec<u8>>>);

impl Write for SharedOutput {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl SharedOutput {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()).expect("UTF-8")
    }
}

/// The hub's lines, parsed, by connection.
fn lines_by_conn(hub: &mut Hub) -> Vec<(ConnId, Value)> {
    hub.take_out()
        .into_iter()
        .map(|(conn, line)| (conn, serde_json::from_str(&line).unwrap()))
        .collect()
}

#[test]
fn the_loop_answers_requests_and_ignores_notifications() {
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"echo","params":{"a":1}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":"two","method":"fail"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"note"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":3,"method":"boom"}"#,
        "\n",
        "not json\n",
        r#"{"jsonrpc":"2.0","id":4,"method":"note"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":5,"method":"no.such.method"}"#,
        "\n",
    );
    let output = SharedOutput::default();
    serve(
        Cursor::new(input.as_bytes().to_vec()),
        output.clone(),
        Mock::default(),
        FakeHost::default(),
        |_| Ok(None),
    )
    .expect("the loop");
    let text = output.text();
    let lines: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}")))
        .collect();
    let by_id = |id: &Value| {
        lines
            .iter()
            .find(|line| line.get("id") == Some(id))
            .unwrap_or_else(|| panic!("a response with id {id}"))
    };
    assert_eq!(by_id(&json!(1))["result"], json!({"a": 1}));
    assert_eq!(
        by_id(&json!("two"))["error"]["code"],
        code::APP_UNKNOWN_VALUE
    );
    assert_eq!(
        by_id(&json!("two"))["error"]["data"]["kind"],
        "unknown-value"
    );
    assert_eq!(by_id(&json!(3))["error"]["code"], code::INTERNAL);
    assert_eq!(by_id(&json!(4))["result"], Value::Null);
    assert_eq!(by_id(&json!(5))["error"]["code"], code::METHOD_NOT_FOUND);
    // The malformed line: a parse error under the null id.
    assert!(
        lines
            .iter()
            .any(|line| { line["id"] == Value::Null && line["error"]["code"] == code::PARSE })
    );
    // Two `note` calls, each queued one notification; the notification request itself got no response.
    let notes: Vec<&Value> = lines
        .iter()
        .filter(|line| line.get("method") == Some(&json!("job.progress")))
        .collect();
    assert_eq!(notes.len(), 2, "{text}");
    assert!(
        lines
            .iter()
            .all(|line| line.get("jsonrpc") == Some(&json!("2.0")))
    );
    // Every answer carries an id; only notifications (which are no answer) go without one.
    assert!(
        lines
            .iter()
            .filter(|line| line.get("result").is_some() || line.get("error").is_some())
            .all(|line| line.get("id").is_some())
    );
}

#[test]
fn shutdown_runs_when_the_client_leaves() {
    let output = SharedOutput::default();
    let (dispatch, host) = (Mock::default(), FakeHost::default());
    let (dispatch_down, host_down) = (dispatch.shut_down.clone(), host.shut_down.clone());
    serve(
        Cursor::new(Vec::<u8>::new()),
        output.clone(),
        dispatch,
        host,
        |_| Ok(None),
    )
    .expect("the loop");
    assert!(output.text().is_empty());
    assert!(dispatch_down.load(Ordering::SeqCst) && host_down.load(Ordering::SeqCst));
}

#[test]
fn two_connections_each_get_only_their_own_answers() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let (a, b) = (ConnId(1), ConnId(2));
    hub.open(a);
    hub.open(b);
    hub.push_line(a, &request(1, "echo"));
    hub.push_line(b, &request(1, "fail"));
    hub.push_line(a, &request(2, "echo"));
    hub.poll(&mut mock, &mut host, None);
    let lines = lines_by_conn(&mut hub);
    let to = |conn: ConnId| -> Vec<&Value> {
        lines
            .iter()
            .filter(|(c, _)| *c == conn)
            .map(|(_, v)| v)
            .collect()
    };
    assert_eq!(to(a).len(), 2);
    assert!(to(a).iter().all(|line| line.get("result").is_some()));
    assert_eq!(to(a)[0]["id"], 1);
    assert_eq!(to(a)[1]["id"], 2);
    assert_eq!(to(b).len(), 1);
    assert_eq!(to(b)[0]["error"]["code"], code::APP_UNKNOWN_VALUE);
}

#[test]
fn a_waiting_answer_comes_on_a_later_poll() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    hub.open(STDIO);
    hub.push_line(
        STDIO,
        &json!({"jsonrpc": "2.0", "id": 7, "method": "later", "params": {"token": 9}}).to_string(),
    );
    hub.push_line(STDIO, &request(8, "step"));
    hub.poll(&mut mock, &mut host, None);
    assert!(hub.take_out().is_empty(), "nothing is ready yet");
    assert!(hub.busy());
    host.ready.insert(9);
    host.frames = 2;
    hub.poll(&mut mock, &mut host, None);
    let lines = lines_by_conn(&mut hub);
    assert_eq!(lines.len(), 2);
    let by_id = |id: u64| &lines.iter().find(|(_, v)| v["id"] == id).unwrap().1;
    assert_eq!(by_id(7)["result"], json!({"token": 9}));
    assert_eq!(by_id(8)["result"], json!({"rendered": 2, "frame": 2}));
    assert!(!hub.busy());
}

#[test]
fn a_closed_connections_waiting_answer_is_dropped() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let a = ConnId(3);
    hub.open(a);
    hub.push_line(
        a,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "later", "params": {"token": 5}}).to_string(),
    );
    hub.poll(&mut mock, &mut host, None);
    hub.close(a, &mut mock, &mut host);
    assert_eq!(host.forgotten, vec![5]);
    host.ready.insert(5);
    hub.poll(&mut mock, &mut host, None);
    assert!(hub.take_out().is_empty());
    assert_eq!(hub.connections(), 0);
}

#[test]
fn a_poll_stops_at_its_budget() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    hub.open(STDIO);
    for id in 1..=5 {
        hub.push_line(STDIO, &request(id, "slow"));
    }
    hub.poll(&mut mock, &mut host, Some(Duration::from_millis(1)));
    assert_eq!(hub.take_out().len(), 1, "one call spent the budget");
    assert!(hub.busy());
    hub.poll(&mut mock, &mut host, None);
    assert_eq!(hub.take_out().len(), 4);
}

#[test]
fn a_jobs_notifications_go_to_the_connection_that_started_it() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let (a, b) = (ConnId(1), ConnId(2));
    hub.open(a);
    hub.open(b);
    hub.push_line(a, &request(1, "note"));
    hub.poll(&mut mock, &mut host, None);
    let lines = lines_by_conn(&mut hub);
    let notes: Vec<ConnId> = lines
        .iter()
        .filter(|(_, v)| v["method"] == "job.progress")
        .map(|(c, _)| *c)
        .collect();
    assert_eq!(notes, vec![a]);
    hub.push_line(b, &request(2, "broadcast"));
    hub.poll(&mut mock, &mut host, None);
    let notes: BTreeSet<ConnId> = lines_by_conn(&mut hub)
        .into_iter()
        .filter(|(_, v)| v["method"] == "job.progress")
        .map(|(c, _)| c)
        .collect();
    assert_eq!(notes, BTreeSet::from([a, b]));
}

#[test]
fn a_malformed_line_is_answered_on_its_connection_only() {
    let mut hub = Hub::new();
    let (a, b) = (ConnId(1), ConnId(2));
    hub.open(a);
    hub.open(b);
    hub.push_line(b, "not json");
    let lines = lines_by_conn(&mut hub);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].0, b);
    assert_eq!(lines[0].1["error"]["code"], code::PARSE);
}

#[test]
fn a_buffered_line_does_not_reopen_a_closed_connection() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let a = ConnId(1);
    hub.open(a);
    hub.close(a, &mut mock, &mut host);
    hub.push_line(a, &request(1, "echo"));
    hub.poll(&mut mock, &mut host, None);
    assert!(hub.take_out().is_empty());
    assert_eq!(hub.connections(), 0);
}

#[test]
fn a_buffered_open_does_not_reopen_a_connection_disconnected_first() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let a = ConnId(1);
    hub.close(a, &mut mock, &mut host);
    hub.open(a);
    hub.push_line(a, &request(1, "echo"));
    hub.poll(&mut mock, &mut host, None);
    assert!(hub.take_out().is_empty());
    assert_eq!(hub.connections(), 0);
}

/// A stdout no one reads: every write waits until the test lets it fail.
struct Unread(std::sync::mpsc::Receiver<()>);

impl Write for Unread {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.recv();
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_parent_that_closes_stdin_and_never_reads_stdout_does_not_keep_the_session_alive() {
    let (release, unread) = std::sync::mpsc::channel();
    let started = std::time::Instant::now();
    serve(
        Cursor::new(format!("{}\n", request(1, "echo")).into_bytes()),
        Unread(unread),
        Mock::default(),
        FakeHost::default(),
        |_| Ok(None),
    )
    .expect("the loop");
    // The writer made no progress: `serve` gave up on it after `WRITER_WAIT` instead of waiting forever.
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    drop(release);
}

#[test]
fn a_disconnect_all_closes_every_connection_below_its_cutoff_and_ignores_their_buffered_events() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let (open, buffered, later) = (ConnId(1), ConnId(2), ConnId(3));
    hub.open(STDIO);
    hub.open(open);
    // `open`'s reader left before its `Closed` was drained; `buffered`'s `Opened` was still queued.
    hub.close_before(later, &mut mock, &mut host);
    hub.open(buffered);
    hub.push_line(open, &request(1, "echo"));
    hub.push_line(buffered, &request(2, "echo"));
    hub.open(later);
    hub.push_line(later, &request(3, "echo"));
    hub.push_line(STDIO, &request(4, "echo"));
    hub.poll(&mut mock, &mut host, None);
    let answered: Vec<ConnId> = hub.take_out().into_iter().map(|(conn, _)| conn).collect();
    assert_eq!(answered, vec![later, STDIO]);
    assert_eq!(hub.ids(), vec![STDIO, later]);
}

#[test]
fn a_connection_is_forgotten_once_its_last_event_or_a_disconnect_all_covers_it() {
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    let (tagged, ended, below) = (ConnId(1), ConnId(2), ConnId(3));
    for conn in [tagged, ended, below] {
        hub.open(conn);
    }
    // The tag disconnects one, then its reader's `Closed` comes; another's reader just ends.
    hub.close(tagged, &mut mock, &mut host);
    hub.ended(tagged, &mut mock, &mut host);
    hub.ended(ended, &mut mock, &mut host);
    assert_eq!(hub.remembered(), 0);
    // One closed before a disconnect-all is covered by its cutoff, and its own entry goes.
    hub.close(below, &mut mock, &mut host);
    hub.close_before(ConnId(4), &mut mock, &mut host);
    assert_eq!(hub.remembered(), 0);
    hub.open(below);
    assert!(hub.ids().is_empty());
}

#[test]
fn a_method_the_host_does_not_offer_is_unavailable() {
    let mut lab = super::backend::Lab::new(&super::Options {
        default_package: None,
        listen: false,
    });
    let mut host = FakeHost::default();
    let error = lab
        .call(&mut host, STDIO, "selftest", None)
        .err()
        .expect("refused");
    assert_eq!(error.code, code::APP_UNAVAILABLE);
    let describe = methods::describe_value(&host);
    assert_eq!(describe["host"], "headless");
    let selftest = describe["methods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "selftest")
        .unwrap();
    assert_eq!(selftest["available"], false);
    assert!(selftest["unavailable"].is_string());
}

#[test]
fn read_targets_parse_by_their_prefix() {
    use super::host::Target;
    assert_eq!(Target::parse("frame"), Some(Target::Frame));
    assert_eq!(
        Target::parse("resource:hdr"),
        Some(Target::Resource("hdr".into()))
    );
    assert_eq!(
        Target::parse("image:render_lab.icon/globe"),
        Some(Target::Image("render_lab.icon/globe".into()))
    );
    assert_eq!(
        Target::parse("view:main"),
        Some(Target::View("main".into()))
    );
    assert_eq!(
        Target::parse("lighting.hdr"),
        Some(Target::Inspect {
            node: "lighting".into(),
            resource: "hdr".into()
        })
    );
    assert_eq!(Target::parse("nothing"), None);
}

#[test]
fn a_connection_refused_a_name_runs_nothing_after_the_refusal() {
    let (refused, other) = (ConnId(7), ConnId(8));
    let (mut hub, mut mock, mut host) = (Hub::new(), Mock::default(), FakeHost::default());
    hub.open(refused);
    hub.open(other);
    hub.push_line(refused, &request(1, "refuse"));
    hub.push_line(refused, &request(2, "echo"));
    hub.push_line(other, &request(3, "echo"));
    hub.poll(&mut mock, &mut host, None);
    hub.push_line(refused, &request(4, "echo"));
    hub.poll(&mut mock, &mut host, None);
    let lines = lines_by_conn(&mut hub);
    let ids: Vec<(ConnId, Value)> = lines
        .iter()
        .map(|(conn, line)| (*conn, line["id"].clone()))
        .collect();
    assert_eq!(ids, vec![(refused, json!(1)), (other, json!(3))]);
    assert_eq!(lines[0].1["error"]["data"]["kind"], "name-taken");
    assert_eq!(hub.take_closing(), vec![refused]);
}

/// Stdin that sends one request, then stays open until the test drops its sender.
struct OpenStdin {
    first: Option<Vec<u8>>,
    open: std::sync::mpsc::Receiver<()>,
}

impl Read for OpenStdin {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if let Some(first) = self.first.take() {
            buf[..first.len()].copy_from_slice(&first);
            return Ok(first.len());
        }
        let _ = self.open.recv();
        Ok(0)
    }
}

/// Stdout whose reader closed: every write fails.
struct Closed;

impl Write for Closed {
    fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_parent_that_closes_stdout_but_keeps_stdin_open_ends_the_session() {
    let (keep_open, open) = std::sync::mpsc::channel();
    let shut_down = Arc::new(AtomicBool::new(false));
    let mock = Mock {
        shut_down: shut_down.clone(),
        ..Mock::default()
    };
    let started = std::time::Instant::now();
    let stdin = OpenStdin {
        first: Some(format!("{}\n", request(1, "echo")).into_bytes()),
        open,
    };
    serve(stdin, Closed, mock, FakeHost::default(), |_| Ok(None)).expect("the loop");
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(shut_down.load(Ordering::SeqCst));
    drop(keep_open);
}

#[test]
fn a_listening_session_holds_consecutive_stdin_lines_once_in_all() {
    use super::server::{STDIN_HOLD, wait_for_room};
    let waiting = std::sync::atomic::AtomicUsize::new(STDIN_HOLD + 1);
    let gone = AtomicBool::new(false);
    let mut held = None;
    let started = std::time::Instant::now();
    assert!(wait_for_room(&waiting, &gone, true, &mut held));
    let first = started.elapsed();
    // Stdout is still full: the next lines pass at once, on the same deadline.
    for _ in 0..5 {
        assert!(wait_for_room(&waiting, &gone, true, &mut held));
    }
    assert!(started.elapsed() - first < Duration::from_millis(500));
    // Once stdout has room the hold ends, and the next one starts afresh.
    waiting.store(0, Ordering::SeqCst);
    assert!(wait_for_room(&waiting, &gone, true, &mut held));
    assert!(held.is_none());
    // A gone writer ends the wait.
    waiting.store(STDIN_HOLD + 1, Ordering::SeqCst);
    gone.store(true, Ordering::SeqCst);
    assert!(!wait_for_room(&waiting, &gone, false, &mut held));
}

#[test]
fn a_refusal_answers_as_the_session_error_it_replaces() {
    let same = |a: RpcError, b: RpcError| {
        assert_eq!((a.code, a.message, a.data), (b.code, b.message, b.data));
    };
    let what = "the values";
    let playing = super::backend::refusal_error(crate::viewer::Refusal::Playing { what });
    assert_eq!(playing.code, code::APP_PLAYING);
    assert_eq!(
        playing.data.as_ref().map(|d| &d["kind"]),
        Some(&json!("playing"))
    );
    same(
        super::backend::refusal_error(crate::viewer::Refusal::Playing { what }),
        super::backend::session_error(SessionError::Playing { what }),
    );
    let none = super::backend::refusal_error(crate::viewer::Refusal::NoTimeline);
    same(
        none,
        RpcError::app(
            code::APP_UNAVAILABLE,
            "unavailable",
            "no timeline is loaded (the window plays one when the homepage's Watch opened it)",
            Value::Null,
        ),
    );
}

#[test]
fn a_refused_camera_animation_leaves_the_users_move_for_the_next_tick() {
    crate::investigation::scoped(crate::values::tests::test_investigation(), || {
        let mut lab = super::backend::Lab::new(&super::Options {
            default_package: None,
            listen: false,
        });
        let mut host = FakeHost {
            viewer: Some(Box::new(App::for_clock_test())),
            ..Default::default()
        };
        let start = |lab: &mut super::backend::Lab, host: &mut FakeHost| {
            let params = json!({"main":{"yaw":75}, "seconds":10, "wait":true});
            let reply = lab
                .call(host, STDIO, "camera.animate", Some(&params))
                .unwrap();
            let Reply::Later(Pending::Dispatch { token }) = reply else {
                panic!("the animation should wait for its last tick");
            };
            token
        };
        let id = start(&mut lab, &mut host);
        let app = host.app().unwrap();
        let mut camera = app.cameras().0;
        camera.yaw += 1.0;
        app.apply(crate::viewer::Change::PlaceMainCamera(camera));

        // The invalid request comes after the user's move in the same poll.
        let invalid = json!({"main":{"bogus":1}, "seconds":1});
        let error = lab
            .call(&mut host, STDIO, "camera.animate", Some(&invalid))
            .err()
            .unwrap();
        assert_eq!(error.code, code::INVALID_PARAMS);
        assert_eq!(error.data.unwrap()["key"], "camera.bogus");
        lab.tick(&mut host);
        assert_eq!(lab.animations.outcome(id), Some("moved"));
        assert_eq!(host.app().unwrap().cameras().0, camera);

        // Playback takes the main camera from the next animation.
        let next = start(&mut lab, &mut host);
        host.app()
            .unwrap()
            .apply(crate::viewer::Change::PlayTimeline { from: None });
        lab.tick(&mut host);
        assert_eq!(lab.animations.outcome(next), Some("interrupted"));
    });
}
