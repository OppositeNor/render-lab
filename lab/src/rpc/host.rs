//! The hosts the hub's calls run on: `Headless`, the offscreen session `render-lab rpc` drives, and (in the
//! desktop lab) the live window the user watches. A method's own code is written once against `Host`: what needs
//! only the open viewer (`app`: values, cameras, GPU times) is the same on both, while opening, drawing, reading,
//! and reloading are the host's, which may answer later (a live window draws on its own clock).

pub mod headless;
pub mod live;

use super::hub::Reply;
use super::image::{self, Format};
use super::protocol::{RpcError, code};
use crate::investigation::Investigation;
use crate::viewer::App;
use crate::viewer::session::{Image, OpenInfo, ReloadReport, SessionError};
use serde_json::{Value, json};

/// Which host answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    /// `render-lab rpc`'s offscreen session.
    Headless,
    /// The desktop lab's window.
    Live,
}

impl HostKind {
    pub fn name(self) -> &'static str {
        match self {
            HostKind::Headless => "headless",
            HostKind::Live => "live",
        }
    }
}

/// What `open` asks for.
pub struct OpenRequest {
    pub investigation: &'static dyn Investigation,
    pub demo: Option<String>,
    pub width: u32,
    pub height: u32,
    pub ui_scale: f32,
    /// Who asks: the changes it makes in a viewer already open come from it (`Source::Agent`).
    pub(crate) source: crate::viewer::Source,
}

/// What `read` reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The whole frame.
    Frame,
    /// The scene area.
    Viewport,
    /// A named view of the frame.
    View(String),
    /// The inspector's image of a resource right after a node.
    Inspect { node: String, resource: String },
    /// A resource as the frame leaves it (after its last writer).
    Resource(String),
    /// A published image, or a PNG resource by its full key.
    Image(String),
}

impl Target {
    /// `target` as `read` takes it: `frame`, `viewport`, `view:<name>`, `resource:<name>`, `image:<key>`, or
    /// `<node>.<resource>`.
    pub fn parse(target: &str) -> Option<Target> {
        if let Some(name) = target.strip_prefix("resource:") {
            return Some(Target::Resource(name.to_string()));
        }
        if let Some(key) = target.strip_prefix("image:") {
            return Some(Target::Image(key.to_string()));
        }
        Some(match target {
            "frame" => Target::Frame,
            "viewport" => Target::Viewport,
            _ => match target.strip_prefix("view:") {
                Some(name) => Target::View(name.to_string()),
                None => {
                    let (node, resource) = target.rsplit_once('.')?;
                    Target::Inspect {
                        node: node.to_string(),
                        resource: resource.to_string(),
                    }
                }
            },
        })
    }
}

/// A `read` call: the target as given, what it names, and how to encode the image.
#[derive(Clone, Debug)]
pub struct ReadRequest {
    pub name: String,
    pub target: Target,
    pub format: Format,
    pub max_side: Option<u32>,
}

/// One host: the session a method's call runs on.
pub trait Host {
    fn kind(&self) -> HostKind;
    /// Why `method` cannot run on this host, if it cannot.
    fn unavailable(&self, method: &str) -> Option<&'static str>;
    /// The investigation open, if one is.
    fn investigation(&self) -> Option<&'static dyn Investigation>;
    /// Its package.
    fn package(&self) -> Option<&'static str>;
    /// The frames the host's viewer has drawn.
    fn frame_count(&self) -> u64;
    /// The open viewer.
    fn app(&mut self) -> Result<&mut App, SessionError>;
    fn open(&mut self, request: OpenRequest) -> Result<Reply, RpcError>;
    /// Draws (or waits for) `frames` frames.
    fn step(&mut self, frames: u32) -> Result<Reply, RpcError>;
    /// Waits for the window to draw `frames` frames, answering `result` with `frame` set (`wait`); a host that
    /// draws only on `step` refuses it.
    fn wait_frames(&mut self, frames: u32, result: Value) -> Result<Reply, RpcError>;
    fn read(&mut self, request: ReadRequest) -> Result<Reply, RpcError>;
    fn reload(&mut self) -> Result<Reply, RpcError>;
    /// The answer of the work `token` names (`Pending::Host`), once it is ready.
    fn complete(&mut self, _token: u64) -> Option<Result<Value, RpcError>> {
        None
    }
    /// The call waiting for `token` is gone (its client left).
    fn forget(&mut self, _token: u64) {}
    /// Lets go of the viewer and its device.
    fn shutdown(&mut self) {}
}

/// What `open` answers.
pub fn open_json(info: &OpenInfo) -> Value {
    json!({
        "investigation": {"package": info.package, "path": info.path, "title": info.title, "engine": info.engine},
        "demo": {"key": info.demo, "title": info.demo_title},
        "scene": info.scene,
        "width": info.width,
        "height": info.height,
        "uiScale": info.ui_scale,
        "frame": info.frame,
        "instance": info.instance,
    })
}

/// What `read` answers for `image`, read when the host's frame count was `frame`.
pub fn read_json(request: &ReadRequest, image: &Image, frame: u64) -> Result<Value, RpcError> {
    let (data, size) = image::encode(&image.rgba, image.size, request.format, request.max_side)
        .map_err(|e| {
            RpcError::app(
                code::APP_IO,
                "io",
                format!("encoding the image: {e:#}"),
                Value::Null,
            )
        })?;
    let mut result = json!({
        "target": request.name,
        "format": request.format.name(),
        "width": size[0],
        "height": size[1],
        "data": data,
        "frame": frame,
    });
    if let Some(rect) = image.rect {
        result["rect"] = image::rect(image.frame, rect);
    }
    Ok(result)
}

/// What `reload` answers.
pub fn reload_json(report: ReloadReport) -> Value {
    let cooked = report.cooked.map(|report| {
        json!({
            "produced": report.produced,
            "kept": report.kept,
            "libraries": report.libraries,
            "removed": report.removed.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
        })
    });
    json!({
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
    })
}
