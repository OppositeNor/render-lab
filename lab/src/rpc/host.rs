//! A poll borrows the runtime's viewer and drives its offscreen frames or waits for the clock.
//! The wire protocol still describes those modes as headless and live.

use super::backend::session_error;
use super::hub::{Pending, Reply};
use super::image::{self, Format};
use super::protocol::{RpcError, code};
use crate::home::AgentOpen;
use crate::investigation::Investigation;
use crate::shot::DemoId;
use crate::viewer::Runtime;
use crate::viewer::Viewer;
use crate::viewer::query::{self, Image, OpenInfo, ReloadReport, SessionError};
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
pub(crate) struct OpenRequest {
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
pub(crate) enum Target {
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
pub(crate) struct ReadRequest {
    pub name: String,
    pub target: Target,
    pub format: Format,
    pub max_side: Option<u32>,
}

/// How many frames a loaded viewer may show another demonstration than an `open` asked for before the `open` is
/// refused: the user went elsewhere.
const MOVED_ON_AFTER: u64 = 30;

/// An `open` records the current viewer's frame count. Navigation clears it when that viewer
/// closes and records any error loading the next viewer.
struct Wanted {
    investigation: &'static dyn Investigation,
    demo: DemoId,
    asked: Option<u64>,
    left: bool,
    failed: Option<String>,
}

/// A `read`, `step`, or `wait` counts frames from one demonstration. Replacing the viewer
/// or switching demonstrations makes the answer `moved-on`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Asked {
    frame: u64,
    instance: u64,
    viewer: u64,
}

impl Asked {
    fn now(app: &Viewer, viewer: u64) -> Self {
        Self {
            frame: app.presented(),
            instance: app.demo_instance(),
            viewer,
        }
    }

    fn step(self, frame: u64, frames: u64, result: &Value) -> Option<Value> {
        if frame < self.frame + frames {
            return None;
        }
        let mut result = result.clone();
        result["frame"] = Value::from(frame);
        Some(result)
    }

    fn gone(self, app: Option<&Viewer>, viewer: u64) -> bool {
        self.viewer != viewer || app.is_some_and(|app| app.demo_instance() != self.instance)
    }
}

/// A frame read back after a redraw, and the viewer's frame count after it.
struct Drawn {
    rgba: Vec<u8>,
    size: [u32; 2],
    frame: u64,
}

/// The controller keeps the current navigation and a shared readback for all clients. Each call's
/// frame and demonstration are stored with the waiting answer in the hub.
#[derive(Default)]
pub(crate) struct Waits {
    viewer: u64,
    generation: u64,
    wanted: Option<Wanted>,
    navigate: Option<AgentOpen>,
    reads: usize,
    buffer: Option<(wgpu::Buffer, [u32; 2])>,
    drawn: Option<Drawn>,
}

impl Waits {
    pub(crate) fn home_message(&mut self) -> Option<AgentOpen> {
        self.navigate.take()
    }

    pub(crate) fn choose_navigation(&mut self, local: bool) -> Option<AgentOpen> {
        let navigation = self.home_message()?;
        if local {
            // The local viewer owns its own load result. Finish the displaced request as moved on.
            self.generation += 1;
            self.wanted = None;
            return None;
        }
        Some(navigation)
    }

    /// The buffer the next redraw of `app` reads its frame back into, when a read waits for one.
    fn readback(&mut self, app: &Viewer) -> Option<&wgpu::Buffer> {
        if self.reads == 0 {
            return None;
        }
        let renderer = app.loaded_renderer()?;
        let size = [renderer.width, renderer.height];
        // A buffer of the frame's size, made again when the window is resized.
        if self.buffer.as_ref().is_none_or(|(_, made)| *made != size) {
            let buffer = crate::readback::readback_buffer(&renderer.gpu.device, size[0], size[1]);
            self.buffer = Some((buffer, size));
        }
        self.buffer.as_ref().map(|(buffer, _)| buffer)
    }

    /// After a redraw of `app` that read the frame back: its pixels, for the reads waiting.
    pub fn drawn(&mut self, app: &Viewer) {
        let (Some((buffer, size)), Some(renderer)) = (self.buffer.as_ref(), app.loaded_renderer())
        else {
            return;
        };
        let rgba =
            crate::readback::read_rgba(&renderer.gpu.device, &renderer.gpu.queue, buffer, *size);
        self.drawn = Some(Drawn {
            rgba,
            size: *size,
            frame: app.presented(),
        });
    }

    /// The viewer closed: the reads and frame waits asked in it are answered `moved-on` (the next viewer's frames
    /// show another subject). When it `failed` to open, the `open`s waiting for it are refused with why.
    pub fn left_viewer(&mut self, failed: Option<&str>) {
        self.viewer += 1;
        if let Some(wanted) = &mut self.wanted {
            wanted.asked = None;
            wanted.left = true;
            wanted.failed = failed.map(str::to_owned);
        }
        self.drawn = None;
        self.buffer = None;
    }
}

/// Whether `a` and `b` are the same investigation.
fn same(a: &'static dyn Investigation, b: &'static dyn Investigation) -> bool {
    crate::investigations::package_of(a) == crate::investigations::package_of(b)
        && a.path() == b.path()
}

/// The demonstration `key` of `investigation` (its first when None).
fn demo_of(
    investigation: &'static dyn Investigation,
    key: Option<&str>,
) -> Result<DemoId, SessionError> {
    let demos = investigation.demos();
    match key {
        Some(key) => demos
            .iter()
            .find(|d| d.key() == key)
            .copied()
            .ok_or_else(|| SessionError::UnknownDemo {
                demo: key.to_string(),
                known: demos.iter().map(|d| d.key()).collect(),
            }),
        None => demos.first().copied().ok_or_else(|| {
            SessionError::Load(format!("{} has no demonstrations", investigation.title()))
        }),
    }
}

/// What `open` answers once `wanted` is on screen in `app`: the headless answer, with the window's size, and the
/// parameters a window does not take.
fn opened(app: &Viewer, wanted: &Wanted) -> Value {
    let investigation = wanted.investigation;
    let size = app.target_size();
    let mut answer = open_json(&OpenInfo {
        package: crate::investigations::package_of(investigation),
        path: investigation.path(),
        title: investigation.title(),
        engine: investigation.engine().name,
        demo: wanted.demo.key(),
        demo_title: investigation.demo_title(wanted.demo),
        scene: investigation.demo_scene(wanted.demo).key(),
        width: size[0],
        height: size[1],
        ui_scale: app.ui_scale(),
        frame: app.presented(),
        instance: app.demo_instance(),
    });
    answer["window"] = json!(size);
    answer["ignored"] = json!(["width", "height", "uiScale"]);
    answer
}

/// Why an `open` stopped waiting: `why`.
fn moved_on(why: &str) -> RpcError {
    RpcError::app(
        code::APP_UNAVAILABLE,
        "moved-on",
        format!("the demonstration was not opened: {why}"),
        Value::Null,
    )
}

/// Why a `read`, `step`, or `wait` (`what`) stopped waiting: the window moved on before it drew the frames.
fn subject_gone(what: &str) -> RpcError {
    RpcError::app(
        code::APP_UNAVAILABLE,
        "moved-on",
        format!(
            "the {what} was not answered: the window left the demonstration it was asked on (another viewer or \
             demonstration) before drawing its frames"
        ),
        Value::Null,
    )
}

/// The part of `drawn` (a frame of `app`) that `target` names.
fn crop(app: &Viewer, drawn: &Drawn, target: &Target) -> Result<Image, SessionError> {
    match target {
        Target::Viewport => query::crop_view(app, &drawn.rgba, drawn.size, None),
        Target::View(name) => query::crop_view(app, &drawn.rgba, drawn.size, Some(name)),
        Target::Frame | Target::Inspect { .. } | Target::Resource(_) | Target::Image(_) => {
            Ok(Image {
                rgba: drawn.rgba.clone(),
                size: drawn.size,
                rect: None,
                frame: drawn.size,
            })
        }
    }
}

/// What a poll can drive. The homepage borrows only the controller's waits.
pub(crate) enum Context<'a> {
    Stepped(&'a mut Runtime),
    Clock {
        app: Option<&'a mut Viewer>,
        state: &'a mut Waits,
    },
}

impl<'a> Context<'a> {
    pub fn clock(app: Option<&'a mut Viewer>, state: &'a mut Waits) -> Self {
        Self::Clock { app, state }
    }

    pub fn stepped(runtime: &'a mut Runtime) -> Self {
        Self::Stepped(runtime)
    }

    pub fn readback(&mut self) -> Option<wgpu::Buffer> {
        let Self::Clock { app, state } = self else {
            return None;
        };
        state.readback(app.as_deref()?).cloned()
    }

    pub fn kind(&self) -> HostKind {
        match self {
            Self::Clock { .. } => HostKind::Live,
            Self::Stepped(_) => HostKind::Headless,
        }
    }

    pub fn unavailable(&self, method: &str) -> Option<&'static str> {
        if matches!(self, Self::Stepped(_)) {
            return None;
        }
        match method {
            "experiment" | "selftest" => Some("would start a second GPU process beside the window"),
            "reload" => Some(
                "is the window's own: it reloads edited shaders as it watches the checkout, and other content when a demonstration is opened again",
            ),
            _ => None,
        }
    }

    pub fn investigation(&self) -> Option<&'static dyn Investigation> {
        match self {
            Self::Stepped(runtime) => runtime.investigation(),
            Self::Clock { app, .. } => app.as_ref().map(|_| crate::investigation::current()),
        }
    }

    pub fn package(&self) -> Option<&'static str> {
        match self {
            Self::Stepped(runtime) => runtime.package(),
            Self::Clock { .. } => self.investigation().map(crate::investigations::package_of),
        }
    }

    pub fn app(&mut self) -> Result<&mut Viewer, SessionError> {
        match self {
            Self::Stepped(runtime) => runtime.app_mut(),
            Self::Clock { app, .. } => app
                .as_deref_mut()
                .filter(|app| !app.is_loading())
                .ok_or(SessionError::NotOpen),
        }
    }

    pub fn open(&mut self, request: OpenRequest) -> Result<Reply, RpcError> {
        let (app, state) = match self {
            Self::Stepped(runtime) => {
                let info = runtime
                    .open(
                        request.investigation,
                        request.demo.as_deref(),
                        request.width,
                        request.height,
                        request.ui_scale,
                    )
                    .map_err(session_error)?;
                return Ok(Reply::Now(open_json(&info)));
            }
            Self::Clock { app, state } => (app, state),
        };
        let investigation = request.investigation;
        let demo = demo_of(investigation, request.demo.as_deref()).map_err(session_error)?;
        state.generation += 1;
        // An earlier navigation may already have sent the viewer back to the homepage.
        let navigating = state.navigate.is_some();
        let asked = match app.as_deref_mut() {
            Some(app)
                if !app.is_loading()
                    && !app.leaving()
                    && !navigating
                    && same(crate::investigation::current(), investigation) =>
            {
                app.select_demo(request.source, demo);
                Some(app.presented())
            }
            app => {
                if let Some(app) = app {
                    app.leave();
                }
                state.navigate = Some(AgentOpen {
                    source: request.source,
                    investigation,
                    demo,
                });
                None
            }
        };
        state.wanted = Some(Wanted {
            investigation,
            demo,
            asked,
            left: app.is_none(),
            failed: None,
        });
        Ok(Reply::Later(Pending::Open {
            generation: state.generation,
        }))
    }

    pub fn step(&mut self, frames: u32) -> Result<Reply, RpcError> {
        if let Self::Stepped(runtime) = self {
            let frame = runtime.step(frames).map_err(session_error)?;
            return Ok(Reply::Now(json!({"frame":frame,"rendered":frames})));
        }
        self.wait_frames(frames, json!({"rendered":frames}))
    }

    pub fn wait_frames(&mut self, frames: u32, result: Value) -> Result<Reply, RpcError> {
        let Self::Clock { state, .. } = self else {
            return Err(RpcError::app(
                code::APP_UNAVAILABLE,
                "unavailable",
                "a headless session draws frames only on `step`; wait for them with `step`",
                Value::Null,
            ));
        };
        let viewer = state.viewer;
        let asked = Asked::now(self.app().map_err(session_error)?, viewer);
        Ok(Reply::Later(Pending::Frames {
            asked,
            frames: u64::from(frames),
            result,
        }))
    }

    pub fn read(&mut self, request: ReadRequest) -> Result<Reply, RpcError> {
        let state = match self {
            Self::Stepped(runtime) => {
                let image = match &request.target {
                    Target::Frame => runtime.read_frame(),
                    Target::Viewport => runtime.read_view(None),
                    Target::View(name) => runtime.read_view(Some(name)),
                    Target::Inspect { node, resource } => runtime.read_resource(node, resource),
                    Target::Resource(resource) => runtime.read_last(resource),
                    Target::Image(key) => runtime.read_image(key),
                }
                .map_err(session_error)?;

                return read_json(&request, &image, runtime.frame_count()).map(Reply::Now);
            }
            Self::Clock { state, .. } => state,
        };
        let viewer = state.viewer;
        let app = self.app().map_err(session_error)?;
        // What is not the frame is read now: an inspector's render inside the poll, or an image.
        let investigation = crate::investigation::current();
        let now = match &request.target {
            Target::Inspect { node, resource } => {
                Some(query::inspect_image(app, investigation, node, resource))
            }
            Target::Resource(resource) => Some(
                query::last_writer(investigation, resource)
                    .and_then(|node| query::inspect_image(app, investigation, &node, resource)),
            ),
            Target::Image(key) => Some(query::published_image(app, investigation, key)),
            Target::Frame | Target::Viewport | Target::View(_) => None,
        };
        if let Some(image) = now {
            let image = image.map_err(session_error)?;
            return read_json(&request, &image, app.presented()).map(Reply::Now);
        }
        // A view's name is checked now, against the frame drawn last; its pixels come with the next one.
        if let Target::View(name) = &request.target {
            query::check_view(app, name).map_err(session_error)?;
        }

        let asked = Asked::now(app, viewer);
        if let Self::Clock { state, .. } = self {
            state.reads += 1;
        }
        Ok(Reply::Later(Pending::Read { asked, request }))
    }

    pub fn reload(&mut self) -> Result<Reply, RpcError> {
        if let Self::Stepped(runtime) = self {
            return runtime
                .reload()
                .map(reload_json)
                .map(Reply::Now)
                .map_err(session_error);
        }
        // `unavailable` refuses it before it gets here.
        Err(RpcError::app(
            code::APP_UNAVAILABLE,
            "unavailable",
            "`reload` is not available on the window",
            Value::Null,
        ))
    }

    pub fn complete_open(&mut self, generation: u64) -> Option<Result<Value, RpcError>> {
        let Self::Clock { app, state } = self else {
            return None;
        };
        if generation != state.generation {
            return Some(Err(moved_on("another navigation took precedence")));
        }
        let wanted = state.wanted.as_ref()?;
        let answer = wanted.complete(app.as_deref(), state.navigate.is_some())?;
        state.wanted = None;
        Some(answer)
    }

    pub fn forget_open(&mut self, generation: u64) {
        if let Self::Clock { state, .. } = self
            && state.generation == generation
        {
            state.wanted = None;
            state.navigate = None;
        }
    }

    pub fn complete_step(
        &self,
        asked: Asked,
        frames: u64,
        result: &Value,
    ) -> Option<Result<Value, RpcError>> {
        let Self::Clock { app, state } = self else {
            return None;
        };
        if asked.gone(app.as_deref(), state.viewer) {
            return Some(Err(subject_gone("step or wait")));
        }
        let app = app.as_deref()?;
        if app.is_loading() {
            return None;
        }
        asked.step(app.presented(), frames, result).map(Ok)
    }

    pub fn complete_read(
        &mut self,
        asked: Asked,
        request: &ReadRequest,
    ) -> Option<Result<Value, RpcError>> {
        let Self::Clock { app, state } = self else {
            return None;
        };
        let answer = if asked.gone(app.as_deref(), state.viewer) {
            Err(subject_gone("read"))
        } else {
            let app = app.as_deref()?;
            let drawn = state.drawn.as_ref().filter(|d| d.frame > asked.frame)?;
            crop(app, drawn, &request.target)
                .map_err(session_error)
                .and_then(|image| read_json(request, &image, drawn.frame))
        };
        self.finish_read();
        Some(answer)
    }

    pub fn finish_read(&mut self) {
        if let Self::Clock { state, .. } = self {
            state.reads -= 1;
            if state.reads == 0 {
                state.drawn = None;
            }
        }
    }
}

impl Wanted {
    fn complete(&self, app: Option<&Viewer>, navigating: bool) -> Option<Result<Value, RpcError>> {
        if let Some(why) = &self.failed {
            let error = RpcError::app(
                code::APP_LOAD_FAILED,
                "load-failed",
                format!("the viewer could not be opened: {why}"),
                Value::Null,
            );
            return Some(Err(error));
        }
        let Some(app) = app else {
            // An `open` the homepage is still navigating to keeps waiting; one whose viewer went away (the user
            // left it, or left the new one during its intro) is refused.
            if navigating {
                return None;
            }
            return Some(Err(moved_on(
                "the window was left before the demonstration opened",
            )));
        };
        // A viewer that is leaving (for this `open`'s navigation, or another) is not the one it opens.
        if app.is_loading() || app.leaving() {
            return None;
        }
        let matches = same(crate::investigation::current(), self.investigation)
            && app.model().shot().demo == self.demo;
        // The viewer it was asked in counts from `asked`; one opened after the old one closed, from zero.
        let since = self.asked.or(self.left.then_some(0));
        if !matches {
            let gone = since.is_some_and(|since| app.presented() > since + MOVED_ON_AFTER);
            if gone {
                return Some(Err(moved_on(
                    "the window shows another demonstration (the user went elsewhere)",
                )));
            }
            return None;
        }
        // The camera's glide into the shot ends first, so the frames an agent reads next are of the shot.
        if app.presented() <= self.asked.unwrap_or(0) || app.intro_playing() {
            return None;
        }
        let answer = opened(app, self);
        Some(Ok(answer))
    }
}

/// What `open` answers.
pub(crate) fn open_json(info: &OpenInfo) -> Value {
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
pub(crate) fn read_json(
    request: &ReadRequest,
    image: &Image,
    frame: u64,
) -> Result<Value, RpcError> {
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
pub(crate) fn reload_json(report: ReloadReport) -> Value {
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

#[cfg(test)]
mod tests;
