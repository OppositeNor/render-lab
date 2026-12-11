//! The session's methods, one static table: each method's name, description, parameter and result schemas, and
//! the function that runs it. `describe` reads the table and the dispatcher looks methods up in it, so the two
//! cannot drift.

use super::backend::{self, Lab};
use super::image::{self, Format};
use super::protocol::{self, RpcError, code};
use serde_json::{Map, Value, json};

/// Runs one method for `Lab`.
pub type Handler = fn(&mut Lab, Option<&Value>) -> Result<Value, RpcError>;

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
        handler: open_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "step",
        description: "Draw frames offscreen, as the viewer's redraws would, one at a time (default 1).",
        params: step_params,
        result: object_result,
        handler: step_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "read",
        description: "Read the whole frame, the scene area, a named view, or the inspector's image of `<node>.<resource>` after that node, as a base64 PNG or raw RGBA.",
        params: read_params,
        result: object_result,
        handler: read_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "values.list",
        description: "The open investigation's values: keys, types, defaults, ranges, units, labels, text, and choices (the same as `values --json`).",
        params: none_params,
        result: array_result,
        handler: values_list_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "values.set",
        description: "Set values by key, as the dock's sliders do (linked values follow); reads back what each key is now.",
        params: values_set_params,
        result: object_result,
        handler: values_set_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "camera.get",
        description: "The main and free cameras the frame shows, and which one it is drawn from.",
        params: none_params,
        result: object_result,
        handler: camera_get_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "camera.set",
        description: "Place the main and/or free camera by absolute fields (target, yaw, pitch, distance, fov; free also `on`).",
        params: camera_set_params,
        result: object_result,
        handler: camera_set_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "graph",
        description: "The open investigation's frame as a render graph: passes in order, what each reads and writes, lifetimes, the WGSL check, and the source index's engine passes (the same as `graph --json`).",
        params: none_params,
        result: object_result,
        handler: graph_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "perf",
        description: "The frame's GPU time per pass (mean, p95, last) and the recent frames' GPU and wall-clock times; `timestamps` is false without timestamp queries.",
        params: none_params,
        result: object_result,
        handler: perf_handler,
        needs_session: true,
        draws: false,
    },
    Method {
        name: "reload",
        description: "Cook the checkout's packages and read edited content again (shaders, text, scripts, scenes), reopening the current demonstration with its values and camera kept; content that does not validate is reported and the last good content keeps running.",
        params: none_params,
        result: object_result,
        handler: reload_handler,
        needs_session: true,
        draws: true,
    },
    Method {
        name: "experiment",
        description: "Run an experiment (a file or a package resource key) as a job in a child process, writing its results into `out`; `job.progress`/`job.finished` report it.",
        params: experiment_params,
        result: object_result,
        handler: experiment_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "selftest",
        description: "Run the current investigation's self-test as a job in a child process, writing its report into the job's folder; `job.progress`/`job.finished` report it.",
        params: selftest_params,
        result: object_result,
        handler: selftest_handler,
        needs_session: false,
        draws: true,
    },
    Method {
        name: "job.status",
        description: "A job's state, its last progress lines, its output folder, and its result (the self-test's report or the experiment's manifest and results).",
        params: job_id_params,
        result: object_result,
        handler: job_status_handler,
        needs_session: false,
        draws: false,
    },
    Method {
        name: "job.cancel",
        description: "Stop a running job (its child process); it stays `running` and `cancelling` until `job.finished`.",
        params: job_id_params,
        result: object_result,
        handler: job_cancel_handler,
        needs_session: false,
        draws: false,
    },
];

/// The method `name`, if the server has one.
pub fn find(name: &str) -> Option<&'static Method> {
    METHODS.iter().find(|m| m.name == name)
}

/// What `describe` returns: every method, and the error codes a client can expect.
pub fn describe_value() -> Value {
    let methods: Vec<Value> = METHODS
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "description": m.description,
                "params": (m.params)(),
                "result": (m.result)(),
                "needsSession": m.needs_session,
                "draws": m.draws,
            })
        })
        .collect();
    json!({
        "protocol": "jsonrpc-2.0",
        "server": {"name": "render-lab", "version": env!("CARGO_PKG_VERSION")},
        "methods": methods,
        "notifications": ["job.progress", "job.finished"],
        "errors": [
            {"code": code::PARSE, "kind": "parse", "description": "the line was not JSON"},
            {"code": code::INVALID_REQUEST, "kind": "invalid-request", "description": "not a JSON-RPC 2.0 request"},
            {"code": code::METHOD_NOT_FOUND, "kind": "method-not-found", "description": "no such method"},
            {"code": code::INVALID_PARAMS, "kind": "invalid-params", "description": "the parameters are missing, unknown, or of the wrong type"},
            {"code": code::INTERNAL, "kind": "internal", "description": "the method failed inside the lab"},
            {"code": code::APP_NOT_OPEN, "kind": "not-open", "description": "no demonstration is open"},
            {"code": code::APP_UNKNOWN_INVESTIGATION, "kind": "unknown-investigation", "description": "no investigation has that name"},
            {"code": code::APP_UNAVAILABLE_INVESTIGATION, "kind": "unavailable-investigation", "description": "the investigation cannot run on this machine"},
            {"code": code::APP_UNKNOWN_DEMO, "kind": "unknown-demo", "description": "the investigation has no demonstration of that key"},
            {"code": code::APP_LOAD_FAILED, "kind": "load-failed", "description": "the scene did not load"},
            {"code": code::APP_UNKNOWN_VALUE, "kind": "unknown-value", "description": "the investigation has no value of that key"},
            {"code": code::APP_OUT_OF_RANGE, "kind": "out-of-range", "description": "the value is outside its range"},
            {"code": code::APP_BUSY, "kind": "busy", "description": "a job is running; drawing and loading wait for it"},
            {"code": code::APP_UNKNOWN_JOB, "kind": "unknown-job", "description": "no job has that id"},
            {"code": code::APP_RELOAD_FAILED, "kind": "reload-failed", "description": "the content could not be reloaded"},
            {"code": code::APP_GPU_UNAVAILABLE, "kind": "gpu-unavailable", "description": "no GPU could be opened"},
            {"code": code::APP_IO, "kind": "io", "description": "a file or process failed"},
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
            "target": {"type": "string", "description": "`frame` (default), `viewport`, `view:<name>`, or `<node>.<resource>`"},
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
fn params_object<'a>(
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

fn missing(key: &str) -> RpcError {
    RpcError::invalid_params(format!("`{key}` is required"), "missing-parameter")
}

fn wrong_type(key: &str, expected: &str) -> RpcError {
    RpcError::invalid_params(format!("`{key}` is a {expected}"), "parameter-type")
}

fn required_str(map: Option<&Map<String, Value>>, key: &str) -> Result<String, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Err(missing(key)),
        Some(Value::String(text)) => Ok(text.clone()),
        Some(_) => Err(wrong_type(key, "string")),
    }
}

fn optional_str(map: Option<&Map<String, Value>>, key: &str) -> Result<Option<String>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(wrong_type(key, "string")),
    }
}

fn optional_u32(map: Option<&Map<String, Value>>, key: &str) -> Result<Option<u32>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

fn optional_i64(map: Option<&Map<String, Value>>, key: &str) -> Result<Option<i64>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_i64()
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

/// A whole number within its schema's bounds.
fn bounded_u32(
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
fn bounded_f32(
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

fn optional_u64(map: Option<&Map<String, Value>>, key: &str) -> Result<Option<u64>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_u64()
            .map(Some)
            .ok_or_else(|| wrong_type(key, "whole number")),
        Some(_) => Err(wrong_type(key, "whole number")),
    }
}

fn optional_f32(map: Option<&Map<String, Value>>, key: &str) -> Result<Option<f32>, RpcError> {
    match map.and_then(|m| m.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_f64()
            .map(|n| Some(n as f32))
            .ok_or_else(|| wrong_type(key, "number")),
        Some(_) => Err(wrong_type(key, "number")),
    }
}

fn describe_handler(_: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    Ok(describe_value())
}

fn investigations_handler(_: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    Ok(Value::Array(crate::investigations::list_json()))
}

fn packages_handler(_: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    Ok(Value::Array(crate::packages::report_json()))
}

fn open_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["package", "demo", "width", "height", "uiScale"])?;
    let package = required_str(map, "package")?;
    let investigation = lab.investigation(&package)?;
    if let Some(why) = crate::investigations::unavailable_reason(investigation) {
        return Err(RpcError::app(
            code::APP_UNAVAILABLE_INVESTIGATION,
            "unavailable-investigation",
            format!("package `{package}` cannot run on this machine: it {why}"),
            json!({"package": package, "reason": why}),
        ));
    }
    let demo = optional_str(map, "demo")?;
    let width = bounded_u32(map, "width", 64, 8192)?.unwrap_or(1600);
    let height = bounded_u32(map, "height", 64, 8192)?.unwrap_or(900);
    let ui_scale = bounded_f32(map, "uiScale", 0.4, 1.5)?.unwrap_or(crate::text::DEFAULT_UI_SCALE);
    let info = lab
        .session
        .open(investigation, demo.as_deref(), width, height, ui_scale)
        .map_err(backend::session_error)?;
    Ok(json!({
        "investigation": {"package": info.package, "path": info.path, "title": info.title, "engine": info.engine},
        "demo": {"key": info.demo, "title": info.demo_title},
        "scene": info.scene,
        "width": info.width,
        "height": info.height,
        "uiScale": info.ui_scale,
        "frame": info.frame,
    }))
}

fn step_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["frames"])?;
    let frames = optional_u32(map, "frames")?.unwrap_or(1);
    if frames > 100_000 {
        return Err(RpcError::invalid_params(
            "`frames` is at most 100000",
            "parameter-type",
        ));
    }
    let frame = lab.session.step(frames).map_err(backend::session_error)?;
    Ok(json!({"frame": frame, "rendered": frames}))
}

fn read_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["target", "format", "maxSide"])?;
    let target = optional_str(map, "target")?.unwrap_or_else(|| "frame".into());
    let format = match optional_str(map, "format")?.as_deref() {
        None | Some("png") => Format::Png,
        Some(name) => Format::parse(name)
            .ok_or_else(|| RpcError::invalid_params("`format` is png or raw", "parameter-type"))?,
    };
    let max_side = image::parse_max_side(optional_i64(map, "maxSide")?)
        .map_err(|e| RpcError::invalid_params(format!("{e:#}"), "parameter-type"))?;
    let read = if target == "frame" {
        lab.session.read_frame()
    } else if target == "viewport" {
        lab.session.read_view(None)
    } else if let Some(name) = target.strip_prefix("view:") {
        lab.session.read_view(Some(name))
    } else if let Some((node, resource)) = target.rsplit_once('.') {
        lab.session.read_resource(node, resource)
    } else {
        return Err(RpcError::invalid_params(
            format!("no target `{target}` (frame, viewport, view:<name>, or <node>.<resource>)"),
            "unknown-target",
        ));
    };
    let read_image = read.map_err(backend::session_error)?;
    let source_frame = read_image.frame;
    let frame = lab.session.frame_count();
    let (data, size) =
        image::encode(&read_image.rgba, read_image.size, format, max_side).map_err(|e| {
            RpcError::app(
                code::APP_IO,
                "io",
                format!("encoding the image: {e:#}"),
                Value::Null,
            )
        })?;
    let mut result = json!({
        "target": target,
        "format": format.name(),
        "width": size[0],
        "height": size[1],
        "data": data,
        "frame": frame,
    });
    if let Some(rect) = read_image.rect {
        result["rect"] = image::rect(source_frame, rect);
    }
    Ok(result)
}

fn values_list_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    let entries = lab.session.values().map_err(backend::session_error)?;
    Ok(Value::Array(crate::values::json(&entries)))
}

fn values_set_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["values"])?;
    let values = match map.and_then(|map| map.get("values")) {
        Some(Value::Object(values)) => values,
        None | Some(Value::Null) => return Err(missing("values")),
        Some(_) => return Err(wrong_type("values", "object")),
    };
    let read_back = lab
        .session
        .set_values(values)
        .map_err(backend::session_error)?;
    Ok(json!({
        "set": values.keys().cloned().collect::<Vec<_>>(),
        "values": read_back,
    }))
}

fn camera_get_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    let (main, free) = lab.session.cameras().map_err(backend::session_error)?;
    Ok(camera_json(main, free))
}

fn camera_set_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["main", "free"])?;
    let main = camera_object(map, "main")?;
    let free = camera_object(map, "free")?;
    let (main, free) = lab
        .session
        .set_camera(main, free)
        .map_err(backend::session_error)?;
    Ok(camera_json(main, free))
}

/// One `main`/`free` object of `camera.set`, if it is one.
fn camera_object<'a>(
    map: Option<&'a Map<String, Value>>,
    key: &str,
) -> Result<Option<&'a Map<String, Value>>, RpcError> {
    match map.and_then(|map| map.get(key)) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(object)) => Ok(Some(object)),
        Some(_) => Err(wrong_type(key, "object")),
    }
}

/// The cameras as JSON.
fn camera_json(main: crate::camera::OrbitCamera, free: crate::camera::FreeCamera) -> Value {
    json!({
        "main": {
            "target": main.target,
            "yaw": main.yaw,
            "pitch": main.pitch,
            "distance": main.distance,
            "fov": main.fov,
        },
        "free": {
            "on": free.on,
            "target": free.target,
            "yaw": free.yaw,
            "pitch": free.pitch,
            "distance": free.distance,
            "fov": free.fov,
        },
        "view": if free.on { "free" } else { "main" },
    })
}

fn graph_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    let investigation = lab
        .session
        .investigation()
        .ok_or_else(|| backend::session_error(crate::viewer::session::SessionError::NotOpen))?;
    let report = crate::graph::GraphReport::of(investigation).map_err(|e| {
        RpcError::app(
            code::APP_LOAD_FAILED,
            "load-failed",
            format!("the frame graph: {e:#}"),
            Value::Null,
        )
    })?;
    Ok(report.json())
}

fn perf_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    let view = lab.session.performance().map_err(backend::session_error)?;
    Ok(json!({
        "gpu": view.gpu,
        "timestamps": view.timestamps,
        "passes": view.passes.iter().map(|(name, mean, p95, last)| json!({
            "name": name, "meanMs": mean, "p95Ms": p95, "lastMs": last
        })).collect::<Vec<_>>(),
        "totalsMs": view.totals,
        "framesMs": view.frames,
    }))
}

fn reload_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    protocol::empty_params(params)?;
    let report = lab.session.reload().map_err(backend::session_error)?;
    let cooked = report.cooked.map(|report| {
        json!({
            "produced": report.produced,
            "kept": report.kept,
            "libraries": report.libraries,
            "removed": report.removed.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
        })
    });
    Ok(json!({
        "ok": report.errors.is_empty(),
        "cooked": cooked,
        "reloaded": report.reloaded,
        "errors": report.errors,
        "reopened": report.reopened,
        "demo": report.demo,
        "frame": report.frame,
        "restart": [
            "package manifests (imports, exports, libraries, demos)",
            "package code (src/, Cargo.toml, build.rs, its library)",
            "params.toml and demos/",
            "tagged WGSL values and struct layouts",
            "shading.toml",
            "environment, teapot, and terrain decodes",
        ],
    }))
}

/// A job id from `job.status`/`job.cancel`: a whole number of at least one.
fn job_id(map: Option<&Map<String, Value>>) -> Result<u64, RpcError> {
    let id = optional_u64(map, "id")?.ok_or_else(|| missing("id"))?;
    if id == 0 {
        return Err(RpcError::invalid_params(
            "`id` is at least 1",
            "parameter-type",
        ));
    }
    Ok(id)
}

/// The package a job is for: its parameter, or the open investigation's, or `--package`.
fn package_for(lab: &Lab, given: Option<&str>) -> Result<String, RpcError> {
    lab.package_arg(given).ok_or_else(|| {
        RpcError::invalid_params(
            "name a package, or open an investigation first",
            "missing-parameter",
        )
    })
}

/// A path a job writes or reads: absolute or relative to the current directory as given, else relative to the
/// lab's root (a resource key stays as it is).
fn job_path(given: &str) -> std::path::PathBuf {
    let path = std::path::Path::new(given);
    if path.is_absolute() || path.exists() {
        return path.to_path_buf();
    }
    let rooted = crate::resources::root().join(path);
    if rooted.exists() {
        rooted
    } else {
        path.to_path_buf()
    }
}

/// The folder a job writes into when the client does not name one.
fn job_dir(kind: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    crate::resources::root()
        .join("build")
        .join("rpc")
        .join(format!("{kind}-{}-{stamp}", std::process::id()))
}

fn job_error(message: String) -> RpcError {
    RpcError::app(code::APP_IO, "io", message, Value::Null)
}

fn experiment_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["package", "file", "out"])?;
    let file = required_str(map, "file")?;
    let package = package_for(lab, optional_str(map, "package")?.as_deref())?;
    let out = optional_str(map, "out")?
        .map(|given| job_path(&given))
        .unwrap_or_else(|| job_dir("experiment"));
    let file = job_path(&file);
    let args = vec![
        "--package".to_string(),
        package,
        "experiment".to_string(),
        file.display().to_string(),
        "--out".to_string(),
        out.display().to_string(),
    ];
    let job = lab
        .jobs
        .start("experiment", args, out, None)
        .map_err(job_error)?;
    Ok(json!({"job": job, "kind": "experiment"}))
}

fn selftest_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["package", "timeline", "workDir", "ffmpeg"])?;
    let package = package_for(lab, optional_str(map, "package")?.as_deref())?;
    let out = job_dir("selftest");
    let report = out.join("selftest.json");
    let work = optional_str(map, "workDir")?
        .map(|given| job_path(&given))
        .unwrap_or_else(|| out.join("work"));
    let mut args = vec![
        "--package".to_string(),
        package,
        "selftest".to_string(),
        "--report".to_string(),
        report.display().to_string(),
        "--work-dir".to_string(),
        work.display().to_string(),
    ];
    if let Some(timeline) = optional_str(map, "timeline")? {
        args.push("--timeline".to_string());
        args.push(job_path(&timeline).display().to_string());
    }
    if let Some(ffmpeg) = optional_str(map, "ffmpeg")? {
        args.push("--ffmpeg".to_string());
        args.push(job_path(&ffmpeg).display().to_string());
    }
    let job = lab
        .jobs
        .start("selftest", args, out, Some(report))
        .map_err(job_error)?;
    Ok(json!({"job": job, "kind": "selftest"}))
}

fn job_status_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = job_id(map)?;
    lab.jobs
        .status(id)
        .map(|status| status.json())
        .ok_or_else(|| {
            RpcError::app(
                code::APP_UNKNOWN_JOB,
                "unknown-job",
                format!("no job {id}"),
                json!({"id": id}),
            )
        })
}

fn job_cancel_handler(lab: &mut Lab, params: Option<&Value>) -> Result<Value, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = job_id(map)?;
    let cancelled = lab.jobs.cancel(id);
    // The job's state after the request: still `running` (and `cancelling`) until its child is killed and reaped.
    let Some(status) = lab.jobs.status(id) else {
        return Err(RpcError::app(
            code::APP_UNKNOWN_JOB,
            "unknown-job",
            format!("no job {id}"),
            json!({"id": id}),
        ));
    };
    let json = status.json();
    Ok(json!({
        "id": id,
        "cancelled": cancelled,
        "state": json["state"],
        "cancelling": json["cancelling"],
    }))
}
