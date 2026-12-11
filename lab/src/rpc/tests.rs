//! The protocol, the method table, and the transport, without a GPU.

use super::methods;
use super::protocol::{self, RpcError, code};
use super::server::{Backend, serve};
use serde_json::{Value, json};
use std::io::Cursor;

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
    let describe = methods::describe_value();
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
    let describe = methods::describe_value();
    assert_eq!(describe["protocol"], "jsonrpc-2.0");
    let errors = describe["errors"].as_array().expect("errors");
    assert!(errors.iter().any(|e| e["code"] == code::APP_UNKNOWN_VALUE));
    assert!(errors.iter().any(|e| e["code"] == code::PARSE));
}

/// A backend that answers a few synthetic methods, queues one notification, and panics on demand.
#[derive(Default)]
struct Mock {
    notes: Vec<String>,
    shut_down: bool,
}

impl Backend for Mock {
    fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, RpcError> {
        match method {
            "echo" => Ok(params.cloned().unwrap_or(Value::Null)),
            "fail" => Err(RpcError::app(
                code::APP_UNKNOWN_VALUE,
                "unknown-value",
                "no value `x`",
                json!({"key": "x"}),
            )),
            "note" => {
                self.notes.push(protocol::notification_line(
                    "job.progress",
                    &json!({"job": 1, "line": "working"}),
                ));
                Ok(Value::Null)
            }
            "boom" => panic!("a broken method"),
            _ => Err(RpcError::method_not_found(method)),
        }
    }

    fn drain_notifications(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    fn shutdown(&mut self) {
        self.shut_down = true;
    }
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
    let mut output = Vec::new();
    serve(
        Cursor::new(input.as_bytes().to_vec()),
        &mut output,
        Mock::default(),
    )
    .expect("the loop");
    let text = String::from_utf8(output).expect("UTF-8");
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

/// A backend whose shutdown set a shared flag.
struct ShutdownMock(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Backend for ShutdownMock {
    fn call(&mut self, method: &str, _: Option<&Value>) -> Result<Value, RpcError> {
        Err(RpcError::method_not_found(method))
    }
    fn shutdown(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn shutdown_runs_when_the_client_leaves() {
    let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut output = Vec::new();
    serve(
        Cursor::new(Vec::<u8>::new()),
        &mut output,
        ShutdownMock(flag.clone()),
    )
    .expect("the loop");
    assert!(output.is_empty());
    assert!(flag.load(std::sync::atomic::Ordering::SeqCst));
}
