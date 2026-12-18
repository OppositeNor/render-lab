//! The JSON-RPC 2.0 envelope: parsing one newline-delimited request, and writing results, errors, and
//! notifications. One server method's own errors are `RpcError`s; the application codes are those `code`
//! names.

use serde_json::{Map, Value, json};

/// The protocol version every message names.
pub const JSONRPC: &str = "2.0";

/// The standard and application error codes.
pub mod code {
    pub const PARSE: i32 = -32700;
    pub const INVALID_REQUEST: i32 = -32600;
    pub const METHOD_NOT_FOUND: i32 = -32601;
    pub const INVALID_PARAMS: i32 = -32602;
    pub const INTERNAL: i32 = -32603;
    pub const APP_NOT_OPEN: i32 = -32000;
    pub const APP_UNKNOWN_INVESTIGATION: i32 = -32001;
    pub const APP_UNAVAILABLE_INVESTIGATION: i32 = -32002;
    pub const APP_UNKNOWN_DEMO: i32 = -32003;
    pub const APP_LOAD_FAILED: i32 = -32004;
    pub const APP_UNKNOWN_VALUE: i32 = -32005;
    pub const APP_OUT_OF_RANGE: i32 = -32006;
    pub const APP_BUSY: i32 = -32007;
    pub const APP_UNKNOWN_JOB: i32 = -32008;
    pub const APP_RELOAD_FAILED: i32 = -32009;
    pub const APP_GPU_UNAVAILABLE: i32 = -32010;
    pub const APP_IO: i32 = -32011;
    pub const APP_UNAVAILABLE: i32 = -32012;
    pub const APP_NAME_TAKEN: i32 = -32013;
    pub const APP_UNNAMED: i32 = -32014;
    pub const APP_PLAYING: i32 = -32015;
}

/// One method's error: its code, message, and, where a client can act on it, structured data (the kind of
/// problem and what it names).
#[derive(Clone, Debug)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    /// One of JSON-RPC's own errors; its `data.kind` names it (`parse`, `invalid-request`, `method-not-found`,
    /// `internal`), as every error's does.
    pub fn new(code: i32, message: impl Into<String>) -> RpcError {
        let kind = match code {
            code::PARSE => "parse",
            code::INVALID_REQUEST => "invalid-request",
            code::METHOD_NOT_FOUND => "method-not-found",
            code::INVALID_PARAMS => "parameters",
            _ => "internal",
        };
        RpcError::app(code, kind, message, Value::Null)
    }

    /// The line was not JSON.
    pub fn parse(message: impl Into<String>) -> RpcError {
        RpcError::new(code::PARSE, message)
    }

    /// A JSON value that is not a valid request.
    pub fn invalid_request(message: impl Into<String>) -> RpcError {
        RpcError::new(code::INVALID_REQUEST, message)
    }

    pub fn method_not_found(method: &str) -> RpcError {
        RpcError::new(
            code::METHOD_NOT_FOUND,
            format!("no method `{method}` (describe lists them)"),
        )
    }

    /// Parameters a method cannot take: the kind is `parameters`, `unknown-parameter`, `missing-parameter`,
    /// `parameter-type`, or one a method names (`unknown-target`, `unknown-tab`, …).
    pub fn invalid_params(message: impl Into<String>, kind: &str) -> RpcError {
        let message = message.into();
        RpcError {
            code: code::INVALID_PARAMS,
            message: message.clone(),
            data: Some(json!({"kind": kind, "message": message})),
        }
    }

    pub fn internal(message: impl Into<String>) -> RpcError {
        RpcError::new(code::INTERNAL, message)
    }

    /// An application error: `kind` names it (`not-open`, `unknown-value`, …) and `data` adds what a client
    /// needs (the key, the range, the known demos, the loader's message).
    pub fn app(code: i32, kind: &str, message: impl Into<String>, data: Value) -> RpcError {
        let message = message.into();
        let mut data = match data {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        data.insert("kind".into(), Value::String(kind.into()));
        data.insert("message".into(), Value::String(message.clone()));
        RpcError {
            code,
            message,
            data: Some(Value::Object(data)),
        }
    }

    fn to_json(&self) -> Value {
        let mut error = Map::new();
        error.insert("code".into(), json!(self.code));
        error.insert("message".into(), json!(self.message));
        if let Some(data) = &self.data {
            error.insert("data".into(), data.clone());
        }
        Value::Object(error)
    }
}

/// One parsed request. `id: None` is a notification: it is executed but never answered.
#[derive(Clone, Debug)]
pub struct Call {
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

/// A line that is not a valid request, with the id to answer under when the line named one.
#[derive(Clone, Debug)]
pub struct RequestError {
    pub id: Option<Value>,
    pub error: RpcError,
    /// False for a well-formed notification with bad parameters: a notification is never answered.
    pub answer: bool,
}

/// Parses one newline-delimited message (without its newline).
pub fn parse(line: &str) -> Result<Call, RequestError> {
    let value: Value = serde_json::from_str(line).map_err(|e| RequestError {
        id: None,
        error: RpcError::parse(format!("not JSON: {e}")),
        answer: true,
    })?;
    let Value::Object(object) = value else {
        return Err(RequestError {
            id: None,
            error: RpcError::invalid_request(
                "a request is a JSON object (batches are not supported)",
            ),
            answer: true,
        });
    };
    // An id is a string, a number, or null; anything else is not a request this server can answer.
    let id = match object.get("id") {
        None => None,
        Some(Value::String(_) | Value::Number(_) | Value::Null) => object.get("id").cloned(),
        Some(_) => {
            return Err(RequestError {
                id: None,
                error: RpcError::invalid_request("an id is a string, a number, or null"),
                answer: true,
            });
        }
    };
    let invalid = |message: &str| RequestError {
        id: id.clone(),
        error: RpcError::invalid_request(message),
        answer: true,
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC) {
        return Err(invalid("jsonrpc must be \"2.0\""));
    }
    let method = match object.get("method") {
        Some(Value::String(method)) => method.clone(),
        _ => return Err(invalid("method is a string")),
    };
    let params = match object.get("params") {
        None => None,
        Some(Value::Object(_)) => object.get("params").cloned(),
        Some(_) => {
            // The request is well formed, so a notification (no id) is left unanswered.
            return Err(RequestError {
                answer: id.is_some(),
                id,
                error: RpcError::invalid_params("params is a JSON object", "parameters"),
            });
        }
    };
    Ok(Call { id, method, params })
}

/// The result a request is answered with, one line.
pub fn result_line(id: &Value, result: &Value) -> String {
    json!({"jsonrpc": JSONRPC, "id": id, "result": result}).to_string()
}

/// The error a request is answered with, one line.
pub fn error_line(id: &Value, error: &RpcError) -> String {
    json!({"jsonrpc": JSONRPC, "id": id, "error": error.to_json()}).to_string()
}

/// A server-to-client notification, one line.
pub fn notification_line(method: &str, params: &Value) -> String {
    json!({"jsonrpc": JSONRPC, "method": method, "params": params}).to_string()
}

/// The parameters a method with none takes: an empty object, or nothing.
pub fn empty_params(params: Option<&Value>) -> Result<(), RpcError> {
    let Some(Value::Object(map)) = params else {
        return match params {
            None => Ok(()),
            Some(_) => Err(RpcError::invalid_params(
                "params is a JSON object",
                "parameters",
            )),
        };
    };
    if let Some(key) = map.keys().next() {
        return Err(RpcError::invalid_params(
            format!("this method takes no parameters, not `{key}`"),
            "unknown-parameter",
        ));
    }
    Ok(())
}
