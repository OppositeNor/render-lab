//! The `Lab` behind the hub: it looks a method up in the static table and runs it on the host the call came to.
//! It holds what outlives a host's session: the default package and the jobs.

use super::Options;
use super::agents::Agents;
use super::animate::Animations;
use super::host::Context;
use super::hub::{ConnId, Dispatch, Reply};
use super::jobs::Jobs;
use super::methods::{self, Ctx};
use super::protocol::{RpcError, code};
use crate::investigation::Investigation;
use crate::viewer::query::SessionError;
use serde_json::{Value, json};

pub struct Lab {
    /// `--package`: the package methods that let one be left out use when no investigation is open.
    pub default_package: Option<String>,
    /// The experiment and self-test jobs, one GPU job at a time.
    pub jobs: Jobs,
    /// The values and cameras an agent animates.
    pub animations: Animations,
    /// The agents connected on the endpoint, by name.
    pub agents: Agents,
}

impl Lab {
    pub fn new(options: &Options) -> Lab {
        Lab {
            default_package: options.default_package.clone(),
            jobs: Jobs::new(),
            animations: Animations::default(),
            agents: Agents::default(),
        }
    }

    /// Runs `method` with `params` on `host` for `conn`; an unknown method is a `method-not-found` error, and one
    /// the host cannot run is `unavailable`.
    pub fn call(
        &mut self,
        host: &mut Context<'_>,
        conn: ConnId,
        method: &str,
        params: Option<&Value>,
    ) -> Result<Reply, RpcError> {
        let Some(entry) = methods::find(method) else {
            return Err(RpcError::method_not_found(method));
        };
        self.agents.check(conn, method)?;
        if let Some(why) = host.unavailable(method) {
            return Err(RpcError::app(
                code::APP_UNAVAILABLE,
                "unavailable",
                format!("`{method}` is not available here: it {why}"),
                json!({"method": method, "host": host.kind().name(), "reason": why}),
            ));
        }
        if entry.draws {
            // A method that draws or loads waits for a running job: one GPU job at a time.
            self.ensure_not_busy()?;
        }
        if entry.needs_session && host.investigation().is_none() {
            return Err(RpcError::app(
                code::APP_NOT_OPEN,
                "not-open",
                "no demonstration is open (call `open`)",
                Value::Null,
            ));
        }
        let rest = if methods::takes_instance(entry) {
            methods::shown_instance(host, params)?
        } else {
            None
        };
        let mut cx = Ctx {
            lab: self,
            host,
            conn,
        };
        (entry.handler)(&mut cx, rest.as_ref().or(params))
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

    /// The `--package` value a job uses: its parameter, or the host's open investigation's (`<package>:<path>`
    /// when the package holds several), or `--package`.
    pub fn package_arg(&self, host: &Context<'_>, given: Option<&str>) -> Option<String> {
        if let Some(given) = given {
            return Some(given.to_string());
        }
        if let (Some(package), Some(investigation)) = (host.package(), host.investigation()) {
            return Some(format!("{package}:{}", investigation.path()));
        }
        self.default_package.clone()
    }
}

impl Dispatch for Lab {
    fn call(
        &mut self,
        host: &mut Context<'_>,
        conn: ConnId,
        method: &str,
        params: Option<&Value>,
    ) -> Result<Reply, RpcError> {
        Lab::call(self, host, conn, method, params)
    }

    fn drain_notifications(&mut self) -> Vec<(Option<ConnId>, String)> {
        self.jobs.drain_notifications()
    }

    fn drain_closing(&mut self) -> Vec<ConnId> {
        self.agents.take_refused()
    }

    fn closed(&mut self, conn: ConnId) {
        self.agents.forget(conn);
        // Its jobs' notifications would reach no one, and no other connection may stop them.
        self.jobs.connection_left(conn);
    }

    fn complete(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        let how = self.animations.outcome(token)?;
        Some(Ok(json!({"id": token, "ended": how})))
    }

    fn forget(&mut self, token: u64) {
        self.animations.forget(token);
    }

    fn tick(&mut self, host: &mut Context<'_>) {
        // An animation moves only the viewer of the investigation it was started on.
        let Some(investigation) = host.investigation().filter(|_| !self.animations.is_empty())
        else {
            self.animations.clear();
            // What moved is read even with nothing to move, so that it does not pile up for a later start.
            if let Ok(app) = host.app() {
                app.take_moved();
            }
            return;
        };
        let id = format!(
            "{}/{}",
            crate::investigations::package_of(investigation),
            investigation.path()
        );
        if let Ok(app) = host.app() {
            let instance = app.demo_instance();
            self.animations
                .tick(app, &id, instance, std::time::Instant::now());
        }
    }

    fn shutdown(&mut self) {
        self.jobs.shutdown();
    }
}

/// `update`'s refusal as the RPC interface reports it: a playing timeline's as a session's `playing`, no timeline
/// as `unavailable`.
pub(crate) fn refusal_error(refusal: crate::viewer::Refusal) -> RpcError {
    match refusal {
        crate::viewer::Refusal::Playing { what } => session_error(SessionError::Playing { what }),
        crate::viewer::Refusal::NoTimeline => RpcError::app(
            code::APP_UNAVAILABLE,
            "unavailable",
            "no timeline is loaded (the window plays one when the homepage's Watch opened it)",
            Value::Null,
        ),
        // The RPC sends no change that can be ignored (a toggle without a timeline).
        crate::viewer::Refusal::Ignored => RpcError::internal("a change the viewer ignored"),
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
        SessionError::UnknownImage { image, known } => RpcError::app(
            code::INVALID_PARAMS,
            "unknown-image",
            message,
            json!({"image": image, "known": known}),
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
        SessionError::Playing { .. } => {
            RpcError::app(code::APP_PLAYING, "playing", message, Value::Null)
        }
        SessionError::Reload(_) => RpcError::app(
            code::APP_RELOAD_FAILED,
            "reload-failed",
            message,
            Value::Null,
        ),
    }
}
