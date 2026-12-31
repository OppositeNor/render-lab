//! Queries on the viewer and the images of its last frame.

mod images;
pub(crate) use images::*;

use crate::investigation::Investigation;
use crate::viewer::*;

/// What a session can be asked for that it cannot give, in the terms the RPC interface reports.
#[derive(Clone, Debug)]
pub enum SessionError {
    /// No demonstration is open.
    NotOpen,
    /// The investigation has no demonstration of that key.
    UnknownDemo {
        demo: String,
        known: Vec<&'static str>,
    },
    /// The scene did not load (the loader's message).
    Load(String),
    /// No GPU device could be made.
    Gpu(String),
    /// The frame graph has no node of that name.
    UnknownNode { node: String, known: Vec<String> },
    /// The frame has no resource of that name.
    UnknownResource {
        resource: String,
        known: Vec<String>,
    },
    /// The frame has no view of that name.
    UnknownView { view: String, known: Vec<String> },
    /// The investigation has no value of that key.
    UnknownValue { key: String },
    /// The value is outside its declared range.
    OutOfRange {
        key: String,
        value: f32,
        range: (f32, f32),
    },
    /// The value's JSON does not fit its type (a number for a vector, an unknown choice, …).
    BadValue { key: String, message: String },
    /// No published image or PNG resource of that key.
    UnknownImage { image: String, known: Vec<String> },
    /// A readback or other I/O failed.
    Io(String),
    /// Cooking or reloading the content failed.
    Reload(String),
    /// The timeline plays its own shot, so `what` would not show (or would be lost when it pauses).
    Playing { what: &'static str },
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionError::NotOpen => write!(f, "no demonstration is open (call `open`)"),
            SessionError::UnknownDemo { demo, known } => write!(
                f,
                "no demonstration `{demo}` (the investigation's: {})",
                known.join(", ")
            ),
            SessionError::Load(message)
            | SessionError::Gpu(message)
            | SessionError::Io(message)
            | SessionError::Reload(message) => write!(f, "{message}"),
            SessionError::UnknownNode { node, known } => write!(
                f,
                "no frame-graph node `{node}` (its nodes: {})",
                known.join(", ")
            ),
            SessionError::UnknownResource { resource, known } => write!(
                f,
                "no resource `{resource}` (the frame's: {})",
                known.join(", ")
            ),
            SessionError::UnknownView { view, known } => {
                write!(f, "no view `{view}` (the frame's: {})", known.join(", "))
            }
            SessionError::UnknownImage { image, known } => write!(
                f,
                "no image `{image}` (the investigation's: {})",
                known.join(", ")
            ),
            SessionError::UnknownValue { key } => write!(f, "no value `{key}`"),
            SessionError::OutOfRange { key, value, range } => write!(
                f,
                "`{key}` is {value}, outside its range {}..{}",
                range.0, range.1
            ),
            SessionError::BadValue { key, message } => write!(f, "`{key}`: {message}"),
            SessionError::Playing { what } => write!(
                f,
                "the timeline is playing its own shot: {what} would not show; pause it (`timeline.pause`) first"
            ),
        }
    }
}

impl std::error::Error for SessionError {}

/// What `reload` did.
pub struct ReloadReport {
    pub cooked: Option<crate::cook::Report>,
    pub reloaded: Vec<String>,
    pub errors: Vec<String>,
    pub reopened: bool,
    pub demo: Option<&'static str>,
    pub frame: u64,
}

/// A read image: RGBA8 rows, its size, and, when it is a part of the frame, where that part was.
pub struct Image {
    pub rgba: Vec<u8>,
    pub size: [u32; 2],
    pub rect: Option<[u32; 4]>,
    /// The whole frame the image is a part of (`size` itself for a frame, the image's size for an inspector).
    pub frame: [u32; 2],
}
/// What `open` returns about what it opened.
pub struct OpenInfo {
    pub package: &'static str,
    pub path: String,
    pub title: &'static str,
    pub engine: &'static str,
    pub demo: &'static str,
    pub demo_title: &'static str,
    pub scene: &'static str,
    pub width: u32,
    pub height: u32,
    pub ui_scale: f32,
    pub frame: u64,
    /// The demonstration instance it shows (`Viewer::demo_instance`), which later calls may name.
    pub instance: u64,
}

/// The last frame's GPU time per pass (and the recent frames' totals); `timestamps` is false when the GPU has no
/// timestamp queries.
pub(crate) fn performance(app: &mut Viewer) -> Result<crate::ui::PerformanceView, SessionError> {
    let Some(renderer) = app.renderer.as_mut() else {
        return Err(SessionError::NotOpen);
    };
    if let Some(timing) = renderer.timing.as_mut() {
        timing.finish(&renderer.gpu.device);
    }
    Ok(renderer.performance_view())
}

/// The performance view as the RPC `perf` answer and `render-lab performance --json` print it.
pub(crate) fn performance_json(view: &crate::ui::PerformanceView) -> serde_json::Value {
    serde_json::json!({
        "gpu": view.gpu.as_str(),
        "timestamps": view.timestamps,
        "passes": view.passes.iter().map(|(name, mean, p95, last)| serde_json::json!({
            "name": name, "meanMs": mean, "p95Ms": p95, "lastMs": last
        })).collect::<Vec<_>>(),
        "totalsMs": &view.totals,
        "framesMs": &view.frames,
    })
}

/// The scene area (`name` None or `viewport`), or the named view, cropped from `frame` (`size`), the last frame
/// `app` drew.
pub(crate) fn crop_view(
    app: &Viewer,
    frame: &[u8],
    size: [u32; 2],
    name: Option<&str>,
) -> Result<Image, SessionError> {
    let rect = view_crop_rect(app, name)?;
    Ok(crop(frame, size, rect))
}

/// The part of the frame `name` is: the scene area (`None` or `viewport`), or the named view's rectangle.
pub(in crate::viewer) fn view_crop_rect(
    app: &Viewer,
    name: Option<&str>,
) -> Result<[u32; 4], SessionError> {
    let layout = app.renderer().frame_layout();
    match name {
        None | Some("viewport") => Ok(layout.viewport_px()),
        Some(name) => view_rect(app, name).ok_or_else(|| SessionError::UnknownView {
            view: name.to_string(),
            known: view_names(app),
        }),
    }
}

/// Whether `name` is a view of the frame `app` drew last.
pub(crate) fn check_view(app: &Viewer, name: &str) -> Result<(), SessionError> {
    if name == "viewport" || view_rect(app, name).is_some() {
        return Ok(());
    }
    Err(SessionError::UnknownView {
        view: name.to_string(),
        known: view_names(app),
    })
}

/// The inspector's key for `<node>.<resource>`, once the frame graph has both and the inspector can show it.
pub(in crate::viewer) fn inspect_key(
    investigation: &'static dyn Investigation,
    node: &str,
    resource: &str,
) -> Result<String, SessionError> {
    let graph = crate::graph::FrameGraph::new(investigation.scene_shading(), &[]);
    if graph.node(node).is_none() {
        return Err(SessionError::UnknownNode {
            node: node.to_string(),
            known: graph.nodes.iter().map(|n| n.name.to_string()).collect(),
        });
    }
    if graph.resource(resource).is_none() {
        return Err(SessionError::UnknownResource {
            resource: resource.to_string(),
            known: graph.resources.iter().map(|r| r.name.to_string()).collect(),
        });
    }
    let key = format!("{node}.{resource}");
    graph
        .inspected(&key)
        .map_err(|message| SessionError::BadValue {
            key: key.clone(),
            message,
        })?;
    Ok(key)
}

/// The inspector's image of `<node>.<resource>` right after `node`: the inspector draws it into its own texture,
/// in one more render of the main view's scene (`Viewer::inspection`), never presented and leaving the window's frame
/// as it was.
pub(crate) fn inspect_image(
    app: &mut Viewer,
    investigation: &'static dyn Investigation,
    node: &str,
    resource: &str,
) -> Result<Image, SessionError> {
    let key = inspect_key(investigation, node, resource)?;
    let (rgba, size) = app
        .inspection(key)
        .ok_or_else(|| SessionError::Io("the inspector drew nothing for that resource".into()))?;
    Ok(Image {
        rgba,
        size,
        rect: None,
        frame: size,
    })
}

/// The pixel rectangle of the frame view `name`.
fn view_rect(app: &Viewer, name: &str) -> Option<[u32; 4]> {
    let renderer = app.renderer.as_ref()?;
    let id = match name {
        "main" => ViewId::MAIN,
        "free" => ViewId::FREE,
        "reference" => ViewId::REFERENCE,
        _ => match name.strip_prefix("pane") {
            Some(number) => ViewId::pane(number.parse().ok()?),
            None => {
                let over = name.strip_prefix("over:")?;
                *renderer
                    .last_overs
                    .iter()
                    .find(|(_, other, _)| *other == over)
                    .map(|(id, _, _)| id)?
            }
        },
    };
    let scale = renderer.frame_layout().scale;
    let rect = renderer
        .last_views
        .iter()
        .find(|(view, _)| *view == id)
        .map(|(_, rect)| *rect)?;
    Some([
        (rect.min.x * scale).round() as u32,
        (rect.min.y * scale).round() as u32,
        (rect.width() * scale).round() as u32,
        (rect.height() * scale).round() as u32,
    ])
}

/// The names a `read` may give a view: the frame's places.
fn view_names(app: &Viewer) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(renderer) = app.renderer.as_ref() {
        for (id, _) in &renderer.last_views {
            match *id {
                ViewId::MAIN => names.push("main".into()),
                ViewId::FREE => names.push("free".into()),
                ViewId::REFERENCE => names.push("reference".into()),
                ViewId(n) if (16..64).contains(&n) => names.push(format!("pane{}", n - 16)),
                _ => {}
            }
        }
        for (_, name, _) in &renderer.last_overs {
            names.push(format!("over:{name}"));
        }
    }
    names
}

/// A rectangle of an RGBA frame, clamped to it; its size comes back in the image.
pub(in crate::viewer) fn crop(rgba: &[u8], size: [u32; 2], rect: [u32; 4]) -> Image {
    let width = size[0].max(1);
    let height = size[1].max(1);
    let x0 = rect[0].min(width - 1);
    let y0 = rect[1].min(height - 1);
    let x1 = rect[0].saturating_add(rect[2]).clamp(x0 + 1, width);
    let y1 = rect[1].saturating_add(rect[3]).clamp(y0 + 1, height);
    let (w, h) = (x1 - x0, y1 - y0);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in y0..y1 {
        let row = ((y * width + x0) * 4) as usize;
        out.extend_from_slice(&rgba[row..row + (w * 4) as usize]);
    }
    Image {
        rgba: out,
        size: [w, h],
        rect: Some([x0, y0, w, h]),
        frame: size,
    }
}

/// The channels `values` resolves to, each checked: a map with one key that does not resolve, or whose number is
/// outside its range, resolves to none of them, so a refused call has nothing to apply.
pub(crate) fn resolve_values(
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<(String, f32)>, SessionError> {
    let mut resolved: Vec<(String, f32)> = Vec::new();
    for (key, value) in map {
        if !crate::values::known(key) {
            return Err(SessionError::UnknownValue { key: key.clone() });
        }
        let channels =
            crate::values::resolve(key, value).map_err(|message| SessionError::BadValue {
                key: key.clone(),
                message,
            })?;
        for (channel, number) in channels {
            if !number.is_finite() {
                return Err(SessionError::BadValue {
                    key: key.clone(),
                    message: "a finite number".into(),
                });
            }
            let number = crate::values::channel(&channel, number).map_err(|out| {
                SessionError::OutOfRange {
                    key: out.key,
                    value: out.value,
                    range: out.range,
                }
            })?;
            resolved.push((channel, number));
        }
    }
    Ok(resolved)
}

/// Each key of `map` as the live shot `state` holds it now (null for one it does not hold).
pub(crate) fn read_back(
    state: &ShotState,
    map: &serde_json::Map<String, serde_json::Value>,
) -> serde_json::Map<String, serde_json::Value> {
    map.keys()
        .map(|key| {
            let value = state
                .try_get_scoped(key)
                .map(|value| value.to_json())
                .unwrap_or(serde_json::Value::Null);
            (key.clone(), value)
        })
        .collect()
}

/// The main and free cameras `main` and `free` name, each over the one `app` shows (both checked, neither placed).
pub(crate) fn camera_targets(
    app: &Viewer,
    main: Option<&serde_json::Map<String, serde_json::Value>>,
    free: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Result<(crate::camera::OrbitCamera, crate::camera::FreeCamera), SessionError> {
    let (mut camera, mut free_camera) = app.cameras();
    if let Some(fields) = main {
        camera = camera_from(fields, camera, "camera")?;
    }
    if let Some(fields) = free {
        free_camera = free_camera_from(fields, free_camera, "freeCamera")?;
    }
    Ok((camera, free_camera))
}

/// The camera fields an object may name.
const CAMERA_FIELDS: &[&str] = &["target", "yaw", "pitch", "distance", "fov"];

/// The main camera with `map`'s fields over `camera`.
fn camera_from(
    map: &serde_json::Map<String, serde_json::Value>,
    mut camera: crate::camera::OrbitCamera,
    scope: &str,
) -> Result<crate::camera::OrbitCamera, SessionError> {
    check_fields(map, scope, CAMERA_FIELDS)?;
    if let Some(target) = map.get("target") {
        camera.target = vector3(target, &format!("{scope}.target"))?;
    }
    if let Some(value) = optional_number(map, "yaw", scope)? {
        camera.yaw = checked(&format!("{scope}.yaw"), value)?;
    }
    if let Some(value) = optional_number(map, "pitch", scope)? {
        camera.pitch = checked(&format!("{scope}.pitch"), value)?;
    }
    if let Some(value) = optional_number(map, "distance", scope)? {
        camera.distance = checked(&format!("{scope}.distance"), value)?;
    }
    if let Some(value) = optional_number(map, "fov", scope)? {
        camera.fov = checked(&format!("{scope}.fov"), value)?;
    }
    Ok(camera)
}

/// The free camera with `map`'s fields over `free`.
fn free_camera_from(
    map: &serde_json::Map<String, serde_json::Value>,
    mut free: crate::camera::FreeCamera,
    scope: &str,
) -> Result<crate::camera::FreeCamera, SessionError> {
    let mut fields = CAMERA_FIELDS.to_vec();
    fields.push("on");
    check_fields(map, scope, &fields)?;
    if let Some(serde_json::Value::Bool(on)) = map.get("on") {
        free.on = *on;
    } else if let Some(other) = map.get("on") {
        return Err(bad(scope, "on", format!("true or false, not {other}")));
    }
    if let Some(target) = map.get("target") {
        free.target = vector3(target, &format!("{scope}.target"))?;
    }
    if let Some(value) = optional_number(map, "yaw", scope)? {
        free.yaw = checked(&format!("{scope}.yaw"), value)?;
    }
    if let Some(value) = optional_number(map, "pitch", scope)? {
        free.pitch = checked(&format!("{scope}.pitch"), value)?;
    }
    if let Some(value) = optional_number(map, "distance", scope)? {
        free.distance = checked(&format!("{scope}.distance"), value)?;
    }
    if let Some(value) = optional_number(map, "fov", scope)? {
        free.fov = checked(&format!("{scope}.fov"), value)?;
    }
    Ok(free)
}

fn bad(scope: &str, key: &str, message: String) -> SessionError {
    SessionError::BadValue {
        key: format!("{scope}.{key}"),
        message,
    }
}

/// Refuses a field no camera object may name.
fn check_fields(
    map: &serde_json::Map<String, serde_json::Value>,
    scope: &str,
    allowed: &[&str],
) -> Result<(), SessionError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(bad(
                scope,
                key,
                format!("no such camera field (its fields: {})", allowed.join(", ")),
            ));
        }
    }
    Ok(())
}

fn optional_number(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    scope: &str,
) -> Result<Option<f32>, SessionError> {
    // A number is checked after its conversion: a finite f64 can still overflow f32 (1e100).
    match map.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Number(number)) => match number.as_f64().map(|n| n as f32) {
            Some(n) if n.is_finite() => Ok(Some(n)),
            _ => Err(bad(scope, key, "a finite number".into())),
        },
        Some(_) => Err(bad(scope, key, "a number".into())),
    }
}

fn vector3(value: &serde_json::Value, key: &str) -> Result<[f32; 3], SessionError> {
    let serde_json::Value::Array(items) = value else {
        return Err(SessionError::BadValue {
            key: key.to_string(),
            message: "[x, y, z]".into(),
        });
    };
    let mut out = [0.0; 3];
    if items.len() != 3 {
        return Err(SessionError::BadValue {
            key: key.to_string(),
            message: "[x, y, z]".into(),
        });
    }
    for (i, item) in items.iter().enumerate() {
        let Some(number) = item.as_f64().map(|n| n as f32).filter(|n| n.is_finite()) else {
            return Err(SessionError::BadValue {
                key: key.to_string(),
                message: "[x, y, z] of finite numbers".into(),
            });
        };
        out[i] = number;
    }
    Ok(out)
}

/// A camera value checked against its declared range (a yaw wraps).
fn checked(key: &str, value: f32) -> Result<f32, SessionError> {
    crate::values::channel(key, value).map_err(|out| SessionError::OutOfRange {
        key: out.key,
        value: out.value,
        range: out.range,
    })
}
