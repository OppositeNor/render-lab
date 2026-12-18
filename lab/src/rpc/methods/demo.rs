//! The methods an agent demonstrates with: a caption of its own over the window, values and cameras animated
//! from where they are, waits, the dock's tabs and the panel opened, and a timeline played or paused.

use super::{
    Ctx, bounded_f32, bounded_u32, missing, optional_str, optional_u64, params_object, wrong_type,
};
use crate::rpc::animate::{Channel, Easing, Pose, Track};
use crate::rpc::backend::session_error;
use crate::rpc::hub::{Pending, Reply};
use crate::rpc::protocol::{RpcError, code};
use crate::shot::PanelMode;
use crate::ui::ViewerAction;
use crate::viewer::session::{self as viewer_session, SessionError};
use crate::viewer::{Change, Msg};
use serde_json::{Map, Value, json};
use std::time::{Duration, Instant};

/// The longest animation or wait, in seconds.
const MOST_SECONDS: f32 = 600.0;

pub(super) fn caption_show_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["text", "seconds"])?;
    let text = match map.and_then(|m| m.get("text")) {
        Some(Value::String(text)) => text.clone(),
        None | Some(Value::Null) => return Err(missing("text")),
        Some(_) => return Err(wrong_type("text", "string")),
    };
    if text.chars().count() > crate::remote::caption::MOST_CHARS
        || text.lines().count() > crate::remote::caption::MOST_LINES
    {
        return Err(RpcError::invalid_params(
            format!(
                "`text` is at most {} characters on {} lines",
                crate::remote::caption::MOST_CHARS,
                crate::remote::caption::MOST_LINES
            ),
            "parameter-type",
        ));
    }
    let seconds = bounded_f32(map, "seconds", 0.0, MOST_SECONDS)?;
    let id = crate::remote::caption::show(&text, seconds, cx.lab.agents.name_of(cx.conn));
    Ok(Reply::Now(json!({"id": id})))
}

pub(super) fn caption_clear_handler(
    _: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = optional_u64(map, "id")?;
    Ok(Reply::Now(
        json!({"cleared": crate::remote::caption::clear(id)}),
    ))
}

/// `seconds`, `easing`, and `wait` of an animation's parameters.
fn timing(map: Option<&Map<String, Value>>) -> Result<(f32, Easing, bool), RpcError> {
    let seconds =
        bounded_f32(map, "seconds", 0.0, MOST_SECONDS)?.ok_or_else(|| missing("seconds"))?;
    let easing = match optional_str(map, "easing")? {
        None => Easing::Smooth,
        Some(name) => Easing::parse(&name).ok_or_else(|| {
            RpcError::invalid_params("`easing` is linear or smooth", "parameter-type")
        })?,
    };
    let wait = match map.and_then(|m| m.get("wait")) {
        None => false,
        Some(Value::Bool(wait)) => *wait,
        Some(_) => return Err(wrong_type("wait", "boolean")),
    };
    Ok((seconds, easing, wait))
}

/// The open investigation, as an animation records it.
fn investigation_id(cx: &Ctx) -> Result<String, RpcError> {
    let investigation = cx
        .host
        .investigation()
        .ok_or_else(|| session_error(SessionError::NotOpen))?;
    Ok(format!(
        "{}/{}",
        crate::investigations::package_of(investigation),
        investigation.path()
    ))
}

/// The answer to an animation's start: its id now, or (`wait`) how it ended, once it has.
fn started(cx: &mut Ctx, id: u64, wait: bool) -> Reply {
    if !wait {
        return Reply::Now(json!({"id": id}));
    }
    cx.lab.animations.wait_for(id);
    Reply::Later(Pending::Dispatch { token: id })
}

pub(super) fn values_animate_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["values", "seconds", "easing", "wait"])?;
    let values = match map.and_then(|m| m.get("values")) {
        Some(Value::Object(values)) => values,
        None | Some(Value::Null) => return Err(missing("values")),
        Some(_) => return Err(wrong_type("values", "object")),
    };
    let (seconds, easing, wait) = timing(map)?;
    let investigation = investigation_id(cx)?;
    let resolved = viewer_session::resolve_values(values).map_err(session_error)?;
    if resolved.is_empty() {
        return Err(RpcError::invalid_params(
            "`values` must name at least one value",
            "missing-parameter",
        ));
    }
    let app = cx.host.app().map_err(session_error)?;
    // A playing timeline owns the shot's values: moving them would not show.
    if app.timeline_playing() {
        return Err(session_error(SessionError::Playing { what: "the values" }));
    }
    let (instance, toggles) = (app.demo_instance(), app.timeline_toggles());
    let shown_free = app.free_camera_shown();
    // Each channel moves from what the window shows now (a free camera's from the camera drawn, which the user's
    // drag may have moved); a whole number, flag, or choice jumps at the end.
    let channels = resolved
        .into_iter()
        .map(|(key, to)| {
            let from = crate::values::Reflect::get(&shown_free, &key)
                .or_else(|| app.model().shot().try_get_scoped(&key))
                .and_then(|value| value.components().first().copied())
                .unwrap_or(to);
            // A view's own value (`view.<name>.<key>`) moves as its key does.
            let entry_key = crate::shot::view_key(&key).map_or(key.as_str(), |(_, inner)| inner);
            let snaps = crate::values::entry(entry_key).is_none_or(|entry| entry.ty.snaps());
            Channel {
                key,
                from,
                to,
                snaps,
            }
        })
        .collect();
    cx.lab.animations.toggles_at_start(toggles);
    let id = cx.lab.animations.start(
        investigation,
        instance,
        seconds,
        easing,
        Track::Values(channels),
    );
    Ok(started(cx, id, wait))
}

pub(super) fn camera_animate_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["main", "free", "seconds", "easing", "wait"])?;
    let camera = |key: &str| match map.and_then(|m| m.get(key)) {
        None => Ok(None),
        Some(Value::Object(fields)) => Ok(Some(fields)),
        Some(_) => Err(wrong_type(key, "object")),
    };
    let (main, free) = (camera("main")?, camera("free")?);
    if main.is_none() && free.is_none() {
        return Err(missing("main` or `free"));
    }
    // Turning the free camera on is not a motion: `camera.set` does it.
    if free.is_some_and(|f| f.contains_key("on")) {
        return Err(RpcError::invalid_params(
            "`free.on` is not animated; turn the free camera on with `camera.set`",
            "unknown-parameter",
        ));
    }
    let (seconds, easing, wait) = timing(map)?;
    let investigation = investigation_id(cx)?;
    let app = cx.host.app().map_err(session_error)?;
    // A playing timeline drops the main camera's edits: the motion is refused before it starts.
    if main.is_some() && app.timeline_playing() {
        return Err(session_error(SessionError::Playing {
            what: "the main camera",
        }));
    }
    let (instance, toggles) = (app.demo_instance(), app.timeline_toggles());
    let (to_main, to_free) =
        viewer_session::camera_targets(app, main, free).map_err(session_error)?;
    // Each camera starts from what the window shows, and is let go if the user moves it before the first step.
    let shown_free = app.free_camera_shown();
    let track = Track::Camera {
        main: main.map(|_| {
            (
                Pose::of_main(&app.model().shot().camera),
                Pose::of_main(&to_main),
            )
        }),
        free: free.map(|_| (Pose::of_free(&shown_free), Pose::of_free(&to_free))),
        left_main: app.model().shot().camera,
        left_free: app.free_camera_placed(),
    };
    cx.lab.animations.toggles_at_start(toggles);
    let id = cx
        .lab
        .animations
        .start(investigation, instance, seconds, easing, track);
    Ok(started(cx, id, wait))
}

pub(super) fn animate_cancel_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["id"])?;
    let id = optional_u64(map, "id")?.ok_or_else(|| missing("id"))?;
    Ok(Reply::Now(
        json!({"cancelled": cx.lab.animations.cancel(id)}),
    ))
}

pub(super) fn wait_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["frames", "seconds"])?;
    let frames = bounded_u32(map, "frames", 0, 100_000)?;
    let seconds = bounded_f32(map, "seconds", 0.0, MOST_SECONDS)?;
    match (frames, seconds) {
        (Some(frames), None) => cx
            .host
            .wait_frames(frames, json!({"waited": {"frames": frames}})),
        (None, Some(seconds)) => Ok(Reply::Later(Pending::Seconds {
            until: Instant::now() + Duration::from_secs_f32(seconds),
            // The number as it was given, not as an f32 holds it.
            result: json!({"waited": {"seconds": map.and_then(|m| m.get("seconds")).cloned()}}),
        })),
        _ => Err(RpcError::invalid_params(
            "give `frames` or `seconds`, one of them",
            "missing-parameter",
        )),
    }
}

/// A name `ui.open` refused, with the names it takes.
fn unknown(what: &str, name: &str, known: Vec<String>) -> RpcError {
    RpcError::app(
        code::INVALID_PARAMS,
        &format!("unknown-{what}"),
        format!("no {what} `{name}` (one of: {})", known.join(", ")),
        json!({what: name, "known": known}),
    )
}

pub(super) fn ui_open_handler(cx: &mut Ctx, params: Option<&Value>) -> Result<Reply, RpcError> {
    let map = params_object(params, &["tab", "panel", "inspect"])?;
    let tab = optional_str(map, "tab")?;
    let panel = optional_str(map, "panel")?;
    let inspect = optional_str(map, "inspect")?;
    let investigation = cx
        .host
        .investigation()
        .ok_or_else(|| session_error(SessionError::NotOpen))?;
    let source = agent_source(cx);
    let app = cx.host.app().map_err(session_error)?;
    // Every name is checked before anything opens.
    let tab = match tab {
        None => None,
        Some(name) => {
            let tabs = app.tab_ids();
            let found = tabs.iter().find(|id| **id == name).copied();
            let known = tabs.iter().map(|id| id.to_string()).collect();
            Some(found.ok_or_else(|| unknown("tab", &name, known))?)
        }
    };
    let panel_name = |mode: &PanelMode| format!("{mode:?}").to_lowercase();
    let panel = match panel {
        None => None,
        Some(name) => Some(
            PanelMode::ALL
                .into_iter()
                .find(|mode| panel_name(mode) == name)
                .ok_or_else(|| {
                    unknown(
                        "panel",
                        &name,
                        PanelMode::ALL.iter().map(panel_name).collect(),
                    )
                })?,
        ),
    };
    // A playing timeline drops panel changes and draws its own shot: only a tab opens while it plays.
    if app.timeline_playing() && (panel.is_some() || inspect.is_some()) {
        return Err(session_error(SessionError::Playing {
            what: "the panel and the inspector",
        }));
    }
    if let Some(key) = &inspect {
        let graph = crate::graph::FrameGraph::new(investigation.scene_shading(), &[]);
        graph.inspected(key).map_err(|message| {
            session_error(SessionError::BadValue {
                key: key.clone(),
                message,
            })
        })?;
    }
    if let Some(tab) = tab {
        let select = Change::Action(ViewerAction::SelectTab(crate::ui::DockTab(tab)));
        let _ = app.send(Msg::new(source.clone(), select));
    }
    if let Some(mode) = panel {
        let _ = app.send(Msg::new(
            source.clone(),
            Change::Action(ViewerAction::SetPanel(mode)),
        ));
    }
    if inspect.is_some() {
        let _ = app.send(Msg::new(source, Change::Inspect(inspect.clone())));
    }
    Ok(Reply::Now(json!({
        "tab": tab,
        "panel": panel.map(|mode| panel_name(&mode)),
        "inspect": inspect,
    })))
}

/// Who a call's changes come from: the calling agent, by its `hello` name (none for an unnamed stdio client).
pub(super) fn agent_source(cx: &Ctx) -> crate::viewer::Source {
    crate::viewer::Source::Agent(cx.lab.agents.name_of(cx.conn).map(str::to_owned))
}

/// The refusal of a timeline method in a viewer without a timeline.
fn no_timeline() -> RpcError {
    RpcError::app(
        code::APP_UNAVAILABLE,
        "unavailable",
        "no timeline is loaded (the window plays one when the homepage's Watch opened it)",
        Value::Null,
    )
}

/// The furthest into a timeline `timeline.play` starts, in seconds (a day).
const LATEST_FROM: f32 = 86_400.0;

pub(super) fn timeline_play_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    let map = params_object(params, &["from"])?;
    let from = bounded_f32(map, "from", 0.0, LATEST_FROM)?;
    let investigation = investigation_id(cx)?;
    let source = agent_source(cx);
    let app = cx.host.app().map_err(session_error)?;
    // The one refusal of playing is that there is no timeline.
    app.play_timeline(source, from).map_err(|_| no_timeline())?;
    let instance = app.demo_instance();
    // Playback now owns the values and the main camera: those tracks end instead of reporting a target they
    // cannot apply.
    cx.lab.animations.playback_started(&investigation, instance);
    Ok(Reply::Now(json!({"playing": true})))
}

pub(super) fn timeline_pause_handler(
    cx: &mut Ctx,
    params: Option<&Value>,
) -> Result<Reply, RpcError> {
    crate::rpc::protocol::empty_params(params)?;
    let source = agent_source(cx);
    let app = cx.host.app().map_err(session_error)?;
    // The one refusal of pausing is that there is no timeline.
    app.pause_timeline(source).map_err(|_| no_timeline())?;
    Ok(Reply::Now(json!({"playing": false})))
}

/// `caption.show`'s parameters.
pub(super) fn caption_show_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "text": {"type": "string", "maxLength": crate::remote::caption::MOST_CHARS, "description": format!("at most {} lines", crate::remote::caption::MOST_LINES)},
            "seconds": {"type": "number", "minimum": 0, "maximum": MOST_SECONDS, "description": "how long it shows (default: until cleared or replaced)"}
        },
        "required": ["text"],
        "additionalProperties": false
    })
}

/// `caption.clear`'s parameters: the id of the caption to clear, if only that one.
pub(super) fn id_params() -> Value {
    json!({
        "type": "object",
        "properties": {"id": {"type": "integer", "minimum": 0}},
        "additionalProperties": false
    })
}

/// `animate.cancel`'s parameters: the animation's id.
pub(super) fn cancel_params() -> Value {
    json!({
        "type": "object",
        "properties": {"id": {"type": "integer", "minimum": 0}},
        "required": ["id"],
        "additionalProperties": false
    })
}

/// `seconds`, `easing`, and `wait`, as each animation takes them.
fn timing_schema() -> Map<String, Value> {
    let schema = json!({
        "seconds": {"type": "number", "minimum": 0, "maximum": MOST_SECONDS},
        "easing": {"type": "string", "enum": ["smooth", "linear"], "description": "default smooth"},
        "wait": {"type": "boolean", "description": "answer when it ends (default: at once, with its id)"}
    });
    match schema {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// `values.animate`'s parameters.
pub(super) fn values_animate_params() -> Value {
    let mut properties = timing_schema();
    properties.insert(
        "values".into(),
        json!({"type": "object", "minProperties": 1, "description": "the values to move to, by key, as `values.set` takes them"}),
    );
    json!({"type": "object", "properties": properties, "required": ["values", "seconds"], "additionalProperties": false})
}

/// `camera.animate`'s parameters.
pub(super) fn camera_animate_params() -> Value {
    let camera = json!({
        "type": "object",
        "properties": {
            "target": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3},
            "yaw": {"type": "number"},
            "pitch": {"type": "number"},
            "distance": {"type": "number"},
            "fov": {"type": "number"}
        },
        "additionalProperties": false
    });
    let mut properties = timing_schema();
    properties.insert("main".into(), camera.clone());
    properties.insert("free".into(), camera);
    json!({
        "type": "object",
        "properties": properties,
        "required": ["seconds"],
        "anyOf": [{"required": ["main"]}, {"required": ["free"]}],
        "additionalProperties": false
    })
}

/// `wait`'s parameters.
pub(super) fn wait_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "frames": {"type": "integer", "minimum": 0, "maximum": 100000},
            "seconds": {"type": "number", "minimum": 0, "maximum": MOST_SECONDS}
        },
        "oneOf": [{"required": ["frames"]}, {"required": ["seconds"]}],
        "additionalProperties": false
    })
}

/// `ui.open`'s parameters.
pub(super) fn ui_open_params() -> Value {
    json!({
        "type": "object",
        "properties": {
            "tab": {"type": "string", "description": "a dock tab's id"},
            "panel": {"type": "string", "enum": PanelMode::ALL.iter().map(|m| format!("{m:?}").to_lowercase()).collect::<Vec<_>>()},
            "inspect": {"type": "string", "description": "`<node>.<resource>`"}
        },
        "additionalProperties": false
    })
}

/// `timeline.play`'s parameters.
pub(super) fn timeline_play_params() -> Value {
    json!({
        "type": "object",
        "properties": {"from": {"type": "number", "minimum": 0, "maximum": LATEST_FROM, "description": "seconds into the timeline"}},
        "additionalProperties": false
    })
}
