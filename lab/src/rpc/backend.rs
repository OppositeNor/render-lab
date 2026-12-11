//! The `Lab` behind the transport: it looks a method up in the static table and runs it. The session it drives
//! (`crate::viewer::session`) is created lazily by the first method that draws.

use super::Options;
use super::jobs::Jobs;
use super::methods;
use super::protocol::{RpcError, code};
use super::server::Backend;
use crate::investigation::Investigation;
use crate::viewer::session::{Session, SessionError};
use serde_json::{Value, json};

pub struct Lab {
    /// `--package`: the package methods that let one be left out use when no investigation is open.
    pub default_package: Option<String>,
    /// The offscreen viewer, made on the first `open` and kept between calls.
    pub session: Session,
    /// The experiment and self-test jobs, one GPU job at a time.
    pub jobs: Jobs,
}

impl Lab {
    pub fn new(options: Options) -> Lab {
        Lab {
            default_package: options.default_package,
            session: Session::new(),
            jobs: Jobs::new(),
        }
    }

    /// Runs `method` with `params`; an unknown method is a `method-not-found` error.
    pub fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, RpcError> {
        let Some(entry) = methods::find(method) else {
            return Err(RpcError::method_not_found(method));
        };
        if entry.draws {
            // A method that draws or loads waits for a running job: one GPU job at a time.
            self.ensure_not_busy()?;
        }
        if entry.needs_session && self.session.investigation().is_none() {
            return Err(RpcError::app(
                code::APP_NOT_OPEN,
                "not-open",
                "no demonstration is open (call `open`)",
                Value::Null,
            ));
        }
        (entry.handler)(self, params)
    }

    /// Refuses a method that draws while a job holds the GPU.
    pub fn ensure_not_busy(&self) -> Result<(), RpcError> {
        if self.is_busy() {
            return Err(RpcError::app(
                code::APP_BUSY,
                "busy",
                "a job is running; drawing and loading wait for it",
                Value::Null,
            ));
        }
        Ok(())
    }

    /// Whether a job runs.
    pub fn is_busy(&self) -> bool {
        self.jobs.running()
    }

    /// The investigation `name` names (a package, or `<package>:<engine>/<feature>`).
    pub fn investigation(&self, name: &str) -> Result<&'static dyn Investigation, RpcError> {
        let every = crate::investigations::every();
        crate::investigations::held(name, &every).map_err(|e| {
            let mut known: Vec<&str> = every
                .iter()
                .map(|i| crate::investigations::package_of(*i))
                .collect();
            known.sort_unstable();
            known.dedup();
            RpcError::app(
                code::APP_UNKNOWN_INVESTIGATION,
                "unknown-investigation",
                format!("{e:#}"),
                json!({"name": name, "known": known}),
            )
        })
    }

    /// The `--package` value a job uses: its parameter, or the open investigation's (`<package>:<path>` when the
    /// package holds several), or `--package`.
    pub fn package_arg(&self, given: Option<&str>) -> Option<String> {
        if let Some(given) = given {
            return Some(given.to_string());
        }
        if let (Some(package), Some(investigation)) =
            (self.session.package(), self.session.investigation())
        {
            return Some(format!("{package}:{}", investigation.path()));
        }
        self.default_package.clone()
    }
}

impl Backend for Lab {
    fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, RpcError> {
        Lab::call(self, method, params)
    }

    fn drain_notifications(&mut self) -> Vec<String> {
        self.jobs.drain_notifications()
    }

    fn shutdown(&mut self) {
        self.jobs.shutdown();
        self.session.shutdown();
    }
}

/// A session's error as the RPC interface reports it: the code, the kind, and what a client needs.
pub fn session_error(error: SessionError) -> RpcError {
    let message = error.to_string();
    match error {
        SessionError::NotOpen => {
            RpcError::app(code::APP_NOT_OPEN, "not-open", message, Value::Null)
        }
        SessionError::UnknownDemo { demo, known } => RpcError::app(
            code::APP_UNKNOWN_DEMO,
            "unknown-demo",
            message,
            json!({"demo": demo, "known": known}),
        ),
        SessionError::Load(_) => {
            RpcError::app(code::APP_LOAD_FAILED, "load-failed", message, Value::Null)
        }
        SessionError::Gpu(_) => RpcError::app(
            code::APP_GPU_UNAVAILABLE,
            "gpu-unavailable",
            message,
            Value::Null,
        ),
        SessionError::UnknownNode { node, known } => RpcError::app(
            code::INVALID_PARAMS,
            "unknown-node",
            message,
            json!({"node": node, "known": known}),
        ),
        SessionError::UnknownResource { resource, known } => RpcError::app(
            code::INVALID_PARAMS,
            "unknown-resource",
            message,
            json!({"resource": resource, "known": known}),
        ),
        SessionError::UnknownView { view, known } => RpcError::app(
            code::INVALID_PARAMS,
            "unknown-view",
            message,
            json!({"view": view, "known": known}),
        ),
        SessionError::UnknownValue { key } => RpcError::app(
            code::APP_UNKNOWN_VALUE,
            "unknown-value",
            message,
            json!({"key": key}),
        ),
        SessionError::OutOfRange { key, value, range } => RpcError::app(
            code::APP_OUT_OF_RANGE,
            "out-of-range",
            message,
            json!({"key": key, "value": value, "range": [range.0, range.1]}),
        ),
        SessionError::BadValue { key, message: why } => RpcError::app(
            code::INVALID_PARAMS,
            "bad-value",
            message,
            json!({"key": key, "why": why}),
        ),
        SessionError::Io(_) => RpcError::app(code::APP_IO, "io", message, Value::Null),
        SessionError::Reload(_) => RpcError::app(
            code::APP_RELOAD_FAILED,
            "reload-failed",
            message,
            Value::Null,
        ),
    }
}
