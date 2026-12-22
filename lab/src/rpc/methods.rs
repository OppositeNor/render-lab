//! The session's methods, one static table: each method's name, description, parameter and result schemas, and
//! the function that runs it. `describe` reads the table and the dispatcher looks methods up in it, so the two
//! cannot drift.

mod demo;
mod jobs;
mod session;

use super::backend::Lab;
use super::host::Context;
use super::hub::{ConnId, Reply};
use super::image;
use super::protocol::{self, RpcError, code};
use serde_json::{Map, Value, json};

/// What a method runs with: the lab (its jobs, its default package), the host the call came to, and the
/// connection that asked (a job's notifications go back to it).
pub struct Ctx<'a, 'runtime> {
    pub lab: &'a mut Lab,
    pub host: &'a mut Context<'runtime>,
    pub conn: ConnId,
}

/// Runs one method.
pub type Handler = fn(&mut Ctx, Option<&Value>) -> Result<Reply, RpcError>;

/// One method of the session.
pub struct Method {
    pub name: &'static str,
    pub description: &'static str,
    /// Its parameters' JSON Schema.
    pub params: fn() -> Value,
    /// Its result's JSON Schema.
    pub result: fn() -> Value,
    pub handler: Handler,
    /// Whether it needs an open demonstration.
    pub needs_session: bool,
    /// Whether it draws with the GPU (or builds one), so a running job makes it busy.
    pub draws: bool,
}

/// Every method the server answers.
pub static METHODS: &[Method] = &[
    Method {
        name: "describe",
        description: "The methods this server answers, with their parameters and results as JSON Schemas.",
        params: none_params,
        result: object_result,
        handler: describe_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "hello",
        description: "Name this agent (on the remote endpoint, before any method but `describe`): 1 to 32 characters, unique among the agents connected, shown in the window's agent list and on its captions. A name in use is refused (`name-taken`, with the names connected) and the connection closed.",
        params: hello_params,
        result: object_result,
        handler: hello_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "investigations",
        description: "The installed investigations: package, path, title, engine, whether it can run here, and its demonstrations.",
        params: none_params,
        result: array_result,
        handler: investigations_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "packages",
        description: "The installed packages: metadata, imports, exports, library, demos, fields (the same as `packages --json`).",
        params: none_params,
        result: array_result,
        handler: packages_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "open",
        description: "Open a demonstration of an installed investigation: its scene loads as the viewer's does and settles, so under the default settings `read` is the frame `viewer:<demo>` shows.",
        params: open_params,
        result: object_result,
        handler: session::open_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "step",
        description: "Draw frames offscreen, as the viewer's redraws would, one at a time (default 1).",
        params: step_params,
        result: object_result,
        handler: session::step_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "read",
        description: "Read the whole frame, the scene area, a named view, the inspector's image of `<node>.<resource>` after that node, a resource as the frame leaves it, or a published image, as a base64 PNG or raw RGBA.",
        params: read_params,
        result: object_result,
        handler: session::read_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "images.list",
        description: "Every target `read` takes now: the frame, its views, each resource (`resource:`) and node's view of it (`<node>.<resource>`), and the published images and the open investigation's package's PNG resources (`image:`), each with its kind; another package's PNG is read by its full key, unlisted.",
        params: none_params,
        result: object_result,
        handler: session::images_list_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "values.list",
        description: "The open investigation's values: keys, types, defaults, ranges, units, labels, text, and choices (the same as `values --json`).",
        params: none_params,
        result: array_result,
        handler: session::values_list_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "values.set",
        description: "Set values by key, as the dock's sliders do (linked values follow); reads back what each key is now.",
        params: values_set_params,
        result: object_result,
        handler: session::values_set_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "camera.get",
        description: "The main and free cameras the frame shows, and which one it is drawn from.",
        params: none_params,
        result: object_result,
        handler: session::camera_get_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "camera.set",
        description: "Place the main and/or free camera by absolute fields (target, yaw, pitch, distance, fov; free also `on`).",
        params: camera_set_params,
        result: object_result,
        handler: session::camera_set_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "graph",
        description: "The open investigation's frame as a render graph: passes in order, what each reads and writes, lifetimes, the WGSL check, and the source index's engine passes (the same as `graph --json`).",
        params: none_params,
        result: object_result,
        handler: session::graph_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "perf",
        description: "The frame's GPU time per pass (mean, p95, last) and the recent frames' GPU and wall-clock times; `timestamps` is false without timestamp queries.",
        params: none_params,
        result: object_result,
        handler: session::perf_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "reload",
        description: "Cook the checkout's packages and read edited content again (shaders, text, scripts, scenes), reopening the current demonstration with its values and camera kept; content that does not validate is reported and the last good content keeps running.",
        params: none_params,
        result: object_result,
        handler: session::reload_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "experiment",
        description: "Run an experiment (a file or a package resource key) as a job in a child process, writing its results into `out`; `job.progress`/`job.finished` report it.",
        params: experiment_params,
        result: object_result,
        handler: jobs::experiment_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "selftest",
        description: "Run the current investigation's self-test as a job in a child process, writing its report into the job's folder; `job.progress`/`job.finished` report it.",
        params: selftest_params,
        result: object_result,
        handler: jobs::selftest_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "job.status",
        description: "A job's state, its last progress lines, its output folder, and its result (the self-test's report or the experiment's manifest and results).",
        params: job_id_params,
        result: object_result,
        handler: jobs::job_status_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "job.cancel",
        description: "Stop a running job (its child process); it stays `running` and `cancelling` until `job.finished`.",
        params: job_id_params,
        result: object_result,
        handler: jobs::job_cancel_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "caption.show",
        description: "Show a caption of the agent's own over the window (the viewer's caption bar, the homepage's foot) until cleared, replaced, or `seconds` are up; text at most 500 characters.",
        params: demo::caption_show_params,
        result: object_result,
        handler: demo::caption_show_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "caption.clear",
        description: "Take the caption away (only if it is `id`, when given).",
        params: demo::id_params,
        result: object_result,
        handler: demo::caption_clear_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "values.animate",
        description: "Move values from where they are to `values` over `seconds` (easing smooth or linear); whole numbers, flags, and choices jump at the end. Answers its id, or when it ends with `wait`.",
        params: demo::values_animate_params,
        result: object_result,
        handler: demo::values_animate_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "camera.animate",
        description: "Move the main and/or free camera to the fields given (target, yaw the short way, pitch, distance, fov) over `seconds`; the user's own drag stops it. Answers its id, or when it ends with `wait`.",
        params: demo::camera_animate_params,
        result: object_result,
        handler: demo::camera_animate_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "animate.cancel",
        description: "Stop an animation where it is.",
        params: demo::cancel_params,
        result: object_result,
        handler: demo::animate_cancel_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "wait",
        description: "Answer once the viewer has drawn `frames` more frames, or `seconds` have passed.",
        params: demo::wait_params,
        result: object_result,
        handler: demo::wait_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "ui.open",
        description: "Open a dock tab (`tab`, its id), the panel (`panel`: values, code, performance, graph, dag, resources, …), and/or the inspector on `<node>.<resource>` (`inspect`).",
        params: demo::ui_open_params,
        result: object_result,
        handler: demo::ui_open_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "timeline.play",
        description: "Play the viewer's timeline (into timeline mode), from `from` seconds if given; refused without a timeline.",
        params: demo::timeline_play_params,
        result: object_result,
        handler: demo::timeline_play_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "timeline.pause",
        description: "Pause the viewer's timeline where it is; refused without a timeline.",
        params: none_params,
        result: object_result,
        handler: demo::timeline_pause_handler,
        needs_session: true,
        draws: false,
    },
];

/// The method `name`, if the server has one.
pub fn find(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.name == name)
}

/// What `describe` returns: every method, and the error codes a client can expect.
pub fn describe_value(host: &Context<'_>) -> Value {
    let methods: Vec<Value> = METHODS
        .iter()
        .map(|m| {
            let mut method = json!({
                "name": m.name,
                "description": m.description,
                "params": (m.params)(),
                "result": (m.result)(),
                "needsSession": m.needs_session,
                "draws": m.draws,
                "available": true,
            });
            if takes_instance(m) {
                with_instance(&mut method["params"]);
            }
            if let Some(why) = host.unavailable(m.name) {
                method["available"] = json!(false);
                method["unavailable"] = json!(why);
            }
            method
        })
        .collect();
    json!({
        "protocol": "jsonrpc-2.0",
        "server": {"name": "render-lab", "version": env!("CARGO_PKG_VERSION")},
        "host": host.kind().name(),
        "methods": methods,
        "notifications": ["job.progress", "job.finished"],
        "errors": [
            {"code": code::PARSE, "kind": "parse", "description": "the line was not JSON"},
            {"code": code::INVALID_REQUEST, "kind": "invalid-request", "description": "not a JSON-RPC 2.0 request"},
            {"code": code::INVALID_REQUEST, "kind": "already-named", "description": "this connection said `hello` already"},
            {"code": code::METHOD_NOT_FOUND, "kind": "method-not-found", "description": "no such method"},
            {"code": code::INVALID_PARAMS, "kind": "parameters", "description": "`params` is not a JSON object"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-parameter", "description": "a parameter the method does not take"},
            {"code": code::INVALID_PARAMS, "kind": "missing-parameter", "description": "a parameter the method needs is missing"},
            {"code": code::INVALID_PARAMS, "kind": "parameter-type", "description": "a parameter of the wrong type, or outside its schema's range"},
            {"code": code::INVALID_PARAMS, "kind": "bad-value", "description": "a value of the wrong shape for its key (`key` names it)"},
            {"code": code::INVALID_PARAMS, "kind": "bad-name", "description": "`hello`'s name is empty or longer than 32 characters"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-target", "description": "a `read` target of no known form"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-node", "description": "no pass of that name in the frame graph (`known` lists them)"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-resource", "description": "no resource of that name (`known` lists them)"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-view", "description": "no view of that name in the frame (`known` lists them)"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-image", "description": "no image of that key (`known` lists them)"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-tab", "description": "no dock tab of that id (`known` lists them)"},
            {"code": code::INVALID_PARAMS, "kind": "unknown-panel", "description": "no panel of that name (`known` lists them)"},
            {"code": code::INTERNAL, "kind": "internal", "description": "the method failed inside the lab"},
            {"code": code::APP_NOT_OPEN, "kind": "not-open", "description": "no demonstration is open"},
            {"code": code::APP_UNKNOWN_INVESTIGATION, "kind": "unknown-investigation", "description": "no investigation has that name"},
            {"code": code::APP_UNAVAILABLE_INVESTIGATION, "kind": "unavailable-investigation", "description": "the investigation cannot run on this machine"},
            {"code": code::APP_UNKNOWN_DEMO, "kind": "unknown-demo", "description": "the investigation has no demonstration of that key"},
            {"code": code::APP_LOAD_FAILED, "kind": "load-failed", "description": "the scene did not load"},
            {"code": code::APP_UNKNOWN_VALUE, "kind": "unknown-value", "description": "the investigation has no value of that key"},
            {"code": code::APP_OUT_OF_RANGE, "kind": "out-of-range", "description": "the value is outside its range"},
            {"code": code::APP_BUSY, "kind": "busy", "description": "a job is running; drawing and loading wait for it"},
            {"code": code::APP_UNKNOWN_JOB, "kind": "unknown-job", "description": "no job of this connection has that id (another connection's jobs are its own)"},
            {"code": code::APP_RELOAD_FAILED, "kind": "reload-failed", "description": "the content could not be reloaded"},
            {"code": code::APP_GPU_UNAVAILABLE, "kind": "gpu-unavailable", "description": "no GPU could be opened"},
            {"code": code::APP_IO, "kind": "io", "description": "a file or process failed"},
            {"code": code::APP_UNAVAILABLE, "kind": "unavailable", "description": "this host does not offer the method (its entry's `unavailable` says why), or the call cannot work in this state (a timeline method with no timeline loaded; a headless `wait` for frames): the message says which"},
            {"code": code::APP_UNAVAILABLE, "kind": "moved-on", "description": "on the window, an `open` replaced by a later one, or whose viewer the user left or moved to another demonstration; a `read`, `step`, or frame `wait` whose viewer or demonstration the window left before drawing its frames; a call whose `instance` is no longer the demonstration shown"},
            {"code": code::APP_NAME_TAKEN, "kind": "name-taken", "description": "another agent connected has that name; `connected` lists them, and the connection is closed"},
            {"code": code::APP_UNNAMED, "kind": "unnamed", "description": "a connection on the endpoint says `hello` with a name before any method but `describe`"},
            {"code": code::APP_PLAYING, "kind": "playing", "description": "the timeline plays its own shot: the panel, the inspector, the main camera, and the values wait for `timeline.pause`"},
        ],
    })
}

/// A method with no parameters: an empty object (or no `params`).
pub fn none_params() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

/// A result that is a JSON object (a method's own schema is documented by its description where it is
/// detailed; `describe` still gives clients the top-level shape).
pub fn object_result() -> Value {
    json!({"type": "object"})
}

/// A result that is a JSON array.
pub fn array_result() -> Value {
    json!({"type": "array"})
}

/// `open`'s parameters.
fn open_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "package": {"type": "string", "description": "the package, or `<package>:<engine>/<feature>`"},
            "demo": {"type": "string", "description": "the demonstration's key (default: the investigation's first)"},
            "width": {"type": "integer", "minimum": 64, "maximum": 8192},
            "height": {"type": "integer", "minimum": 64, "maximum": 8192},
            "uiScale": {"type": "number", "minimum": 0.4, "maximum": 1.5}
        },
        "required": ["package"],
        "additionalProperties": false
    })
}

/// `step`'s parameters.
fn step_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "frames": {"type": "integer", "minimum": 0, "maximum": 100000, "description": "how many frames to draw (default 1)"}
        },
        "additionalProperties": false
    })
}

/// `read`'s parameters.
fn read_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "target": {"type": "string", "description": "`frame` (default), `viewport`, `view:<name>`, `<node>.<resource>`, `resource:<name>` (as the frame leaves it), or `image:<key>` (a published image or PNG resource); `images.list` lists them"},
            "format": {"type": "string", "enum": ["png", "raw"]},
            "maxSide": {"type": "integer", "minimum": 1, "maximum": image::MAX_SIDE, "description": "downscale the longer side to this many pixels"}
        },
        "additionalProperties": false
    })
}

/// `values.set`'s parameters.
fn values_set_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "values": {
                "type": "object",
                "description": "by key: a number, a flag, a vector's numbers, or a choice's option name",
                "additionalProperties": true
            }
        },
        "required": ["values"],
        "additionalProperties": false
    })
}

/// `camera.set`'s parameters.
fn camera_set_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "main": {
                "type": "object",
                "properties": {
                    "target": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "yaw": {"type": "number"},
                    "pitch": {"type": "number"},
                    "distance": {"type": "number"},
                    "fov": {"type": "number"}
                },
                "additionalProperties": false
            },
            "free": {
                "type": "object",
                "properties": {
                    "on": {"type": "boolean"},
                    "target": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
                    "yaw": {"type": "number"},
                    "pitch": {"type": "number"},
                    "distance": {"type": "number"},
                    "fov": {"type": "number"}
                },
                "additionalProperties": false
            }
        },
        "additionalProperties": false
    })
}

/// `experiment`'s parameters.
fn experiment_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "package": {"type": "string", "description": "its package (default: the open investigation's, or --package)"},
            "file": {"type": "string", "description": "the experiment file, or a package resource key"},
            "out": {"type": "string", "description": "where to write the results (default: build/rpc/experiment-…)"}
        },
        "required": ["file"],
        "additionalProperties": false
    })
}

/// `selftest`'s parameters.
fn selftest_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "package": {"type": "string", "description": "its package (default: the open investigation's, or --package)"},
            "timeline": {"type": "string", "description": "also check this built timeline's beats"},
            "workDir": {"type": "string", "description": "where its files go (default: the job's folder)"},
            "ffmpeg": {"type": "string", "description": "the FFmpeg to use"}
        },
        "additionalProperties": false
    })
}

/// A job's id.
fn job_id_params() -> Value {
    json!({
        "type": "object",
        "properties": {"id": {"type": "integer", "minimum": 1}},
        "required": ["id"],
        "additionalProperties": false
    })
}

/// The parameters as an object, refusing fields no method takes.
pub(super) fn params_object<'a>(
    params: Option<&'a Value>,
    allowed: &[&str],
) -> Result<Option<&'a Map<String, Value>>, RpcError> {
    let Some(params) = params else {
        return Ok(None);
    };
    let Value::Object(map) = params else {
        return Err(RpcError::invalid_params(
            "params is a JSON object",
            "parameters",
        ));
    };
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(RpcError::invalid_params(
                format!(
                    "no parameter `{key}` (this method's: {})",
                    if allowed.is_empty() {
                        "none".to_string()
                    } else {
                        allowed.join(", ")
                    }
                ),
                "unknown-parameter",
            ));
        }
    }
    Ok(Some(map))
}

pub(super) fn missing(key: &str) -> RpcError {
    RpcError::invalid_params(format!("`{key}` is required"), "missing-parameter")
}

pub(super) fn wrong_type(key: &str, expected: &str) -> RpcError {
    RpcError::invalid_params(format!("`{key}` is a {expected}"), "parameter-type")
}

pub(super) fn required_str(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<String, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Err(missing(key)),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(wrong_type(key, "string")),
    }
}

pub(super) fn optional_str(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<Option<String>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(wrong_type(key, "string")),
    }
}

pub(super) fn optional_u32(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<Option<u32>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

pub(super) fn optional_i64(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<Option<i64>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::Number(number)) => number
            .as_i64()
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

/// A whole number within its schema's bounds.
pub(super) fn bounded_u32(
    map: Option<&Map<String, Value>>,
    key: &str,
    low: u32,
    high: u32,
) -> Result<Option<u32>, RpcError> {
    let value = optional_u32(map, key)?;
    if let Some(value) = value
        && !(low..=high).contains(&value)
    {
        return Err(RpcError::invalid_params(
            format!("`{key}` is {low} to {high}"),
            "parameter-type",
        ));
    }
    Ok(value)
}

/// A number within its schema's bounds.
pub(super) fn bounded_f32(
    map: Option<&Map<String, Value>>,
    key: &str,
    low: f32,
    high: f32,
) -> Result<Option<f32>, RpcError> {
    let value = optional_f32(map, key)?;
    if let Some(value) = value
        && !(low..=high).contains(&value)
    {
        return Err(RpcError::invalid_params(
            format!("`{key}` is {low} to {high}"),
            "parameter-type",
        ));
    }
    Ok(value)
}

/// A method that needs an open demonstration (or waits for its frames, `takes_instance`) may name the one it
/// means, `instance` (as `open` answered it): it runs only while the host still shows that one, and is answered
/// `moved-on` otherwise. The parameters without `instance` come back for the method to read, or `None` when it was
/// not given.
pub(super) fn shown_instance(
    host: &mut Context<'_>,
    params: Option<&Value>,
) -> Result<Option<Value>, RpcError> {
    let Some(Value::Object(map)) = params else {
        return Ok(None);
    };
    let Some(asked) = optional_u64(Some(map), "instance")? else {
        return Ok(None);
    };
    let shown = host
        .app()
        .map_err(super::backend::session_error)?
        .demo_instance();
    if asked != shown {
        return Err(RpcError::app(
            code::APP_UNAVAILABLE,
            "moved-on",
            format!(
                "demonstration instance {asked} is no longer shown (instance {shown} is): the window moved on \
                 since it was opened"
            ),
            json!({"instance": asked, "shown": shown}),
        ));
    }
    let mut rest = map.clone();
    rest.remove("instance");
    Ok(Some(Value::Object(rest)))
}

/// Whether `method` takes `instance` (`shown_instance`): every method that needs an open demonstration, and `wait`,
/// whose frames are the open demonstration's.
pub(super) fn takes_instance(method: &Method) -> bool {
    method.needs_session || method.name == "wait"
}

/// The parameter every method that `takes_instance` takes (`shown_instance`), added to its schema.
fn with_instance(schema: &mut Value) {
    schema["properties"]["instance"] = json!({
        "type": "integer",
        "minimum": 0,
        "description": "the demonstration instance `open` answered: the call runs only while it is the one shown, and is `moved-on` otherwise"
    });
}

pub(super) fn optional_u64(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<Option<u64>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

pub(super) fn optional_f32(
    map: Option<&Map<String, Value>>,
    key: &str,
) -> Result<Option<f32>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::Number(number)) => number
            .as_f64()
            .map(|n| Some(n as f32))
            .ok_or_else(|| wrong_type(key, "number")),
        Some(_) => Err(wrong_type(key, "number")),
    }
}

fn describe_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    Ok(Reply::Now(describe_value(&*cx.host)))
}

fn hello_params() -> Value {
    json!({
        "type": "object",
        "properties": {"name": {"type": "string", "minLength": 1, "maxLength": super::agents::MOST_CHARS, "description": "how the window shows this agent: a name, or alpha, beta, agent1…"}},
        "required": ["name"],
        "additionalProperties": false
    })
}

fn hello_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let name = match params.and_then(|p| p.get("name")) {
        Some(Value::String(name)) => name.clone(),
        _ => {
            return Err(RpcError::invalid_params(
                "`hello` takes `name`, a string",
                "missing-parameter",
            ));
        }
    };
    if let Some(extra) = params
        .and_then(Value::as_object)
        .and_then(|m| m.keys().find(|k| *k != "name"))
    {
        return Err(RpcError::invalid_params(
            format!("`hello` has no parameter `{extra}`"),
            "unknown-parameter",
        ));
    }
    cx.lab.agents.hello(cx.conn, &name).map(Reply::Now)
}

fn investigations_handler(_: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    Ok(Reply::Now(Value::Array(crate::investigations::list_json())))
}

fn packages_handler(_: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    Ok(Reply::Now(Value::Array(crate::packages::report_json())))
}
