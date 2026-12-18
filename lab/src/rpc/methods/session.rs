//! The session's methods: opening a demonstration, drawing and reading frames, values, cameras, the frame graph,
//! GPU times, and reloading content. Each runs on the host the call came to (`Ctx::host`).

use super::{
    Ctx, bounded_f32, bounded_u32, missing, optional_i64, optional_str, optional_u32,
    params_object, required_str, wrong_type,
};
use crate::rpc::backend::{refusal_error, session_error};
use crate::rpc::host::{OpenRequest, ReadRequest, Target};
use crate::rpc::hub::Reply;
use crate::rpc::image::{self, Format};
use crate::rpc::protocol::{self, RpcError, code};
use crate::viewer::session::{self as viewer_session, SessionError};
use crate::viewer::{Change, Edit, Msg, refuse_while_playing};
use serde_json::{Map, Value, json};

pub(super) fn open_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["package", "demo", "width", "height", "uiScale"])?;
    let package = required_str(map, "package")?;
    let investigation = cx.lab.investigation(&package)?;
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
    let source = super::demo::agent_source(cx);
    cx.host.open(OpenRequest {
        investigation,
        demo,
        width,
        height,
        ui_scale,
        source,
    })
}

pub(super) fn step_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["frames"])?;
    let frames = optional_u32(map, "frames")?.unwrap_or(1);
    if frames > 100_000 {
        return Err(RpcError::invalid_params(
            "`frames` is at most 100000",
            "parameter-type",
        ));
    }
    cx.host.step(frames)
}

pub(super) fn read_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["target", "format", "maxSide"])?;
    let name = optional_str(map, "target")?.unwrap_or_else(|| "frame".into());
    let format = match optional_str(map, "format")?.as_deref() {
        None | Some("png") => Format::Png,
        Some(name) => Format::parse(name)
            .ok_or_else(|| RpcError::invalid_params("`format` is png or raw", "parameter-type"))?,
    };
    let max_side = image::parse_max_side(optional_i64(map, "maxSide")?)
        .map_err(|e| RpcError::invalid_params(format!("{e:#}"), "parameter-type"))?;
    let Some(target) = Target::parse(&name) else {
        return Err(RpcError::invalid_params(
            format!("no target `{name}` (frame, viewport, view:<name>, or <node>.<resource>)"),
            "unknown-target",
        ));
    };
    cx.host.read(ReadRequest {
        name,
        target,
        format,
        max_side,
    })
}

pub(super) fn values_list_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    let _ = cx;
    Ok(Reply::Now(Value::Array(crate::values::json(
        &crate::values::list(),
    ))))
}

pub(super) fn images_list_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    let investigation = cx
        .host
        .investigation()
        .ok_or_else(|| session_error(SessionError::NotOpen))?;
    let app = cx.host.app().map_err(session_error)?;
    let targets: Vec<Value> = crate::viewer::session::targets(app, investigation)
        .into_iter()
        .map(|(target, kind)| json!({"target": target, "kind": kind}))
        .collect();
    Ok(Reply::Now(json!({"targets": targets})))
}

pub(super) fn values_set_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["values"])?;
    let values = match map.and_then(|map| map.get("values")) {
        Some(Value::Object(values)) => values,
        None | Some(Value::Null) => return Err(missing("values")),
        Some(_) => return Err(wrong_type("values", "object")),
    };
    let source = super::demo::agent_source(cx);
    let app = cx.host.app().map_err(session_error)?;
    // A playing timeline draws its own shot: a value set now would not show. Every key resolves before any is set.
    refuse_while_playing(app.model(), Edit::Values).map_err(refusal_error)?;
    let resolved = viewer_session::resolve_values(values).map_err(session_error)?;
    app.send(Msg::new(source, Change::SetValues(resolved)))
        .map_err(refusal_error)?;
    let read_back = viewer_session::read_back(app.model().shot(), values);
    Ok(Reply::Now(json!({
        "set": values.keys().cloned().collect::<Vec<_>>(),
        "values": read_back,
    })))
}

pub(super) fn camera_get_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    let (main, free) = cx.host.app().map_err(session_error)?.cameras();
    Ok(Reply::Now(camera_json(main, free)))
}

pub(super) fn camera_set_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["main", "free"])?;
    let main = camera_object(map, "main")?;
    let free = camera_object(map, "free")?;
    let source = super::demo::agent_source(cx);
    let app = cx.host.app().map_err(session_error)?;
    if main.is_some() {
        // A playing timeline drops the main camera's edits: it refuses both cameras, before either is read.
        refuse_while_playing(app.model(), Edit::MainCamera).map_err(refusal_error)?;
    }
    // Both sides are validated before either is placed: a refused free camera must not move the main one.
    let (to_main, to_free) =
        viewer_session::camera_targets(app, main, free).map_err(session_error)?;
    let cameras = Change::SetCameras {
        main: main.map(|_| to_main),
        free: free.map(|_| to_free),
    };
    app.send(Msg::new(source, cameras)).map_err(refusal_error)?;
    let (main, free) = app.cameras();
    Ok(Reply::Now(camera_json(main, free)))
}

/// One `main`/`free` object of `camera.set`, if it is one.
fn camera_object<'a>(
    map: Option<&'a Map<String, Value>>,
    key: &str,
) -> Result<Option<&'a Map<String, Value>>, RpcError> {
    match map.and_then(|map| map.get(key)) {
        None => Ok(None),
        Some(Value::Object(object)) => Ok(Some(object)),
        Some(_) => Err(wrong_type(key, "object")),
    }
}

/// The cameras as JSON.
pub(crate) fn camera_json(
    main: crate::camera::OrbitCamera,
    free: crate::camera::FreeCamera,
) -> Value {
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

pub(super) fn graph_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    let investigation = cx
        .host
        .investigation()
        .ok_or_else(|| session_error(SessionError::NotOpen))?;
    let report = crate::graph::GraphReport::of(investigation).map_err(|e| {
        RpcError::app(
            code::APP_LOAD_FAILED,
            "load-failed",
            format!("the frame graph: {e:#}"),
            Value::Null,
        )
    })?;
    Ok(Reply::Now(report.json()))
}

pub(super) fn perf_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    let app = cx.host.app().map_err(session_error)?;
    let view = viewer_session::performance(app).map_err(session_error)?;
    Ok(Reply::Now(json!({
        "gpu": view.gpu,
        "timestamps": view.timestamps,
        "passes": view.passes.iter().map(|(name, mean, p95, last)| json!({
            "name": name, "meanMs": mean, "p95Ms": p95, "lastMs": last
        })).collect::<Vec<_>>(),
        "totalsMs": view.totals,
        "framesMs": view.frames,
    })))
}

pub(super) fn reload_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    protocol::empty_params(params)?;
    cx.host.reload()
}
