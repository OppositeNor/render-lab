//! A viewer kept alive between calls: the offscreen `App` one GPU device and one readback buffer, driven by the
//! RPC server's command loop. It is the same viewer the snapshot pages build (`snapshot::load_app`,
//! `snapshot::settle`), so a frame drawn here is the frame a `home --snapshot --page viewer:<demo>` draws.

mod images;
pub use images::*;

use super::*;
use crate::investigation::Investigation;
use crate::readback;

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

/// The demonstration a session has open.
struct Open {
    investigation: &'static dyn Investigation,
    package: &'static str,
    demo: DemoId,
    ui_scale: f32,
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
    /// The demonstration instance it shows (`App::demo_instance`), which later calls may name.
    pub instance: u64,
}

/// One offscreen viewer.
#[derive(Default)]
pub struct Session {
    gpu: Option<Gpu>,
    app: Option<App>,
    buffer: Option<wgpu::Buffer>,
    size: [u32; 2],
    open: Option<Open>,
    /// The frames drawn since `new`: the settle, then each `step`.
    frames: u64,
}

impl Session {
    pub fn new() -> Session {
        Session::default()
    }

    /// The investigation and package open, if one is.
    pub fn investigation(&self) -> Option<&'static dyn Investigation> {
        self.open.as_ref().map(|o| o.investigation)
    }

    pub fn package(&self) -> Option<&'static str> {
        self.open.as_ref().map(|o| o.package)
    }

    /// The frames the viewer has drawn.
    pub fn frame_count(&self) -> u64 {
        self.frames
    }

    /// The GPU device, made on the first `open`.
    fn gpu(&mut self) -> Result<Gpu, SessionError> {
        if self.gpu.is_none() {
            let gpu = Gpu::new(gpu::instance(None), None)
                .map_err(|e| SessionError::Gpu(format!("opening the GPU: {e:#}")))?;
            self.gpu = Some(gpu);
        }
        Ok(self.gpu.as_ref().expect("a GPU").clone())
    }

    /// Loads `investigation`'s demonstration `demo` (its key; the first when None) and settles it as the
    /// snapshot pages do. On failure the previous session stays open and current.
    pub fn open(
        &mut self,
        investigation: &'static dyn Investigation,
        demo: Option<&str>,
        width: u32,
        height: u32,
        ui_scale: f32,
    ) -> Result<OpenInfo, SessionError> {
        self.open_with(investigation, demo, width, height, ui_scale, None)
    }

    /// `open`, with a previous session's values and cameras put back before the settle (a reload keeps what the
    /// user set instead of the demonstration's defaults).
    fn open_with(
        &mut self,
        investigation: &'static dyn Investigation,
        demo: Option<&str>,
        width: u32,
        height: u32,
        ui_scale: f32,
        saved: Option<(
            crate::values::ValueMap,
            crate::camera::OrbitCamera,
            crate::camera::FreeCamera,
        )>,
    ) -> Result<OpenInfo, SessionError> {
        let demos = investigation.demos();
        let known: Vec<&'static str> = demos.iter().map(|d| d.key()).collect();
        let demo =
            match demo {
                Some(key) => *demos.iter().find(|d| d.key() == key).ok_or_else(|| {
                    SessionError::UnknownDemo {
                        demo: key.to_string(),
                        known,
                    }
                })?,
                None => *demos.first().ok_or_else(|| {
                    SessionError::Load(format!("{} has no demonstrations", investigation.title()))
                })?,
            };
        let gpu = self.gpu()?;
        let previous = self.app.as_ref().map(|_| investigation::current());
        investigation::set(investigation);
        let options = ViewerOptions {
            timeline: None,
            audio: None,
            manifest_dir: crate::resources::root().to_path_buf(),
            ui_scale: ui_scale.clamp(0.4, 1.5),
            autotest: None,
            width: width.max(64),
            height: height.max(64),
            locale: Some(crate::i18n::Locale::EN),
            start_frame: 0,
            fullscreen: false,
            narration: crate::config::Config::default().narration,
            tab: None,
            demo: None,
            layout: Default::default(),
            settings: None,
        };
        let ui_scale = options.ui_scale;
        let (mut app, size) = match snapshot::load_app(gpu.clone(), options, Some(demo.key())) {
            Ok(opened) => opened,
            Err(e) => {
                if let Some(previous) = previous {
                    investigation::set(previous);
                }
                return Err(SessionError::Load(format!("{e:#}")));
            }
        };
        // The client asks for `reload`; the desktop's live shader watch would put a notice over the frame.
        app.set_auto_reload(false);
        let state = app.default_state(demo);
        let _ = app.send(Msg::new(Source::Script, Change::ResetShot(Box::new(state))));
        if let Some((values, camera, free_camera)) = saved {
            let parts = Change::SetShotParts {
                values,
                camera,
                free_camera,
            };
            let _ = app.send(Msg::new(Source::Script, parts));
            if free_camera.on {
                app.place_free_camera(Source::Script, free_camera);
            }
        }
        // `perf` reports per-pass GPU times; no panel has to be open for the RPC session.
        app.set_measure_timing(true);
        let buffer = readback::readback_buffer(&gpu.device, size[0], size[1]);
        // The same settle the snapshot pages give a still view: its history fills and its interface eases in,
        // so the first `read` is the frame `viewer:<demo>` shows.
        if let Err(e) = settle_checked(&mut app, &buffer) {
            if let Some(previous) = previous {
                investigation::set(previous);
            }
            return Err(e);
        }
        let info = OpenInfo {
            package: crate::investigations::package_of(investigation),
            path: investigation.path(),
            title: investigation.title(),
            engine: investigation.engine().name,
            demo: demo.key(),
            demo_title: investigation.demo_title(demo),
            scene: investigation.demo_scene(demo).key(),
            width: size[0],
            height: size[1],
            ui_scale,
            frame: snapshot::SETTLE_FRAMES as u64,
            instance: app.demo_instance(),
        };
        self.size = size;
        self.frames = snapshot::SETTLE_FRAMES as u64;
        self.app = Some(app);
        self.buffer = Some(buffer);
        self.open = Some(Open {
            investigation,
            package: info.package,
            demo,
            ui_scale,
        });
        Ok(info)
    }

    /// The open pair of `App` and buffer, as separate fields so a caller can borrow the device too.
    fn parts<'a>(
        app: &'a mut Option<App>,
        buffer: &'a Option<wgpu::Buffer>,
    ) -> Result<(&'a mut App, &'a wgpu::Buffer), SessionError> {
        match (app.as_mut(), buffer.as_ref()) {
            (Some(app), Some(buffer)) => Ok((app, buffer)),
            _ => Err(SessionError::NotOpen),
        }
    }

    /// Draws `frames` frames, one at a time, as the viewer's redraws would.
    pub fn step(&mut self, frames: u32) -> Result<u64, SessionError> {
        let (app, buffer) = Session::parts(&mut self.app, &self.buffer)?;
        for _ in 0..frames {
            app.render(Some(buffer))
                .map_err(|e| SessionError::Load(format!("drawing: {e:#}")))?;
            app.frames += 1;
        }
        self.frames += u64::from(frames);
        Ok(self.frames)
    }

    /// The whole offscreen frame, as the window shows it.
    pub fn read_frame(&mut self) -> Result<Image, SessionError> {
        let (_, buffer) = Session::parts(&mut self.app, &self.buffer)?;
        let gpu = self.gpu.as_ref().expect("a GPU");
        let size = self.size;
        Ok(Image {
            rgba: readback::read_rgba(&gpu.device, &gpu.queue, buffer, size),
            size,
            rect: None,
            frame: size,
        })
    }

    /// The scene area, or the named view: a part of the whole frame.
    pub fn read_view(&mut self, name: Option<&str>) -> Result<Image, SessionError> {
        let (app, buffer) = Session::parts(&mut self.app, &self.buffer)?;
        // The view is checked before the frame is read, so a missing name costs no readback.
        let rect = view_crop_rect(app, name)?;
        let gpu = self.gpu.as_ref().expect("a GPU");
        let size = self.size;
        let frame = readback::read_rgba(&gpu.device, &gpu.queue, buffer, size);
        Ok(crop(&frame, size, rect))
    }

    /// The inspector's image of `<node>.<resource>` right after `node`: the inspector draws it into its own
    /// texture, so this renders once with it and reads it, then renders once without it to leave the session's
    /// frame as it was (the readback buffer is put back byte for byte). The two renders advance the session's
    /// history, and its frame count by two.
    pub fn read_resource(&mut self, node: &str, resource: &str) -> Result<Image, SessionError> {
        let investigation = self
            .open
            .as_ref()
            .map(|o| o.investigation)
            .ok_or(SessionError::NotOpen)?;
        // The target is checked before the frame is saved; the frame's pixels and its views' places are put back
        // together, so a later crop of it stays of the same frame.
        inspect_key(investigation, node, resource)?;
        let (app, buffer) = Session::parts(&mut self.app, &self.buffer)?;
        let gpu = self.gpu.as_ref().expect("a GPU").clone();
        let saved_frame =
            crate::readback::read_buffer(&gpu.device, &gpu.queue, buffer, 0, buffer.size());
        let saved_geometry = app.renderer().geometry();
        let before = app.frames;
        let image = inspect_image(app, Some(buffer), investigation, node, resource);
        gpu.queue.write_buffer(buffer, 0, &saved_frame);
        if let Some(renderer) = app.renderer.as_mut() {
            renderer.restore_geometry(saved_geometry);
        }
        self.frames += app.frames - before;
        image
    }

    /// `resource` as the frame leaves it: the inspector's image right after its last writer.
    pub fn read_last(&mut self, resource: &str) -> Result<Image, SessionError> {
        let investigation = self.investigation().ok_or(SessionError::NotOpen)?;
        let node = last_writer(investigation, resource)?;
        self.read_resource(&node, resource)
    }

    /// The published image or PNG resource `key`.
    pub fn read_image(&mut self, key: &str) -> Result<Image, SessionError> {
        let investigation = self.investigation().ok_or(SessionError::NotOpen)?;
        let app = self.app.as_ref().ok_or(SessionError::NotOpen)?;
        published_image(app, investigation, key)
    }

    /// The open viewer.
    pub fn app_mut(&mut self) -> Result<&mut App, SessionError> {
        self.app.as_mut().ok_or(SessionError::NotOpen)
    }

    /// Cooks the checkout's packages and reads edited content again (shaders, text, scripts, scenes), then opens
    /// the current demonstration afresh with its values and camera kept. A changed scene is validated before
    /// anything is committed (a broken one leaves the run as it was); text and scripts keep their last good state
    /// on an error; a broken shader keeps the old renderer.
    pub fn reload(&mut self) -> Result<ReloadReport, SessionError> {
        let Some(open) = self.open.as_ref() else {
            return Err(SessionError::NotOpen);
        };
        let (investigation, demo, ui_scale) = (open.investigation, open.demo, open.ui_scale);
        let size = self.size;
        let (content, mut errors, scenes_ok) = changed_content();
        if !scenes_ok {
            return Ok(reload_report(
                None,
                Vec::new(),
                errors,
                false,
                demo,
                self.frames,
            ));
        }
        let cooked = crate::resources::build_packages()
            .map_err(|e| SessionError::Reload(format!("cooking the packages: {e:#}")))?;
        if content.is_empty() {
            return Ok(reload_report(
                cooked,
                Vec::new(),
                errors,
                false,
                demo,
                self.frames,
            ));
        }
        let (reloaded, mut applied_errors, reopened) =
            self.apply_reload(investigation, demo, size, ui_scale, content)?;
        errors.append(&mut applied_errors);
        Ok(reload_report(
            cooked,
            reloaded,
            errors,
            reopened,
            demo,
            self.frames,
        ))
    }

    /// Commits the candidates, reloads text and scripts, and reopens the demonstration with its state kept.
    fn apply_reload(
        &mut self,
        investigation: &'static dyn Investigation,
        demo: DemoId,
        size: [u32; 2],
        ui_scale: f32,
        content: Vec<crate::resources::Content>,
    ) -> Result<(Vec<String>, Vec<String>, bool), SessionError> {
        let mut errors = Vec::new();
        let text_changed = content
            .iter()
            .any(|candidate| candidate.source.ends_with(".ftl"));
        // Any package's scene counts: a cached description of another investigation's scene is stale too.
        let scenes_changed = content
            .iter()
            .any(|candidate| crate::scene::SceneId::from_resource(&candidate.id).is_some());
        let scripts_changed = content
            .iter()
            .any(|candidate| candidate.id.contains(".script/"));
        let (reloaded, previous) = crate::resources::commit_content(content);
        if scenes_changed {
            crate::scene::invalidate();
            crate::entity::invalidate();
        }
        if text_changed {
            errors.extend(crate::i18n::reload());
        }
        if scripts_changed {
            match crate::script::runtime::check() {
                Ok(_) => crate::script::runtime::reload(),
                Err(e) => errors.push(format!("scripts: {e}")),
            }
        }
        let rollback = |session: &mut Session| {
            crate::resources::restore_content(previous);
            if scenes_changed {
                crate::scene::invalidate();
                crate::entity::invalidate();
            }
            // The old bytes are back: restore the loaded text tables and scripts to them.
            let _ = crate::i18n::reload();
            if scripts_changed {
                crate::script::runtime::reload();
            }
            let _ = session;
        };
        if !errors.is_empty() {
            rollback(self);
            return Ok((reloaded, errors, false));
        }
        // Any change reopens the demonstration with its values and camera kept: a shader or scene needs the new
        // renderer, and a still frame shows a text or script edit too, settling exactly as `open` does.
        let saved = self.app.as_ref().map(|app| {
            (
                app.model.shot().values.clone(),
                app.model.shot().camera,
                app.model.shot().free_camera,
            )
        });
        // A panic while reopening (a text key the new content lacks) is a failed reload, rolled back like an error.
        let reopened = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.open_with(
                investigation,
                Some(demo.key()),
                size[0],
                size[1],
                ui_scale,
                saved,
            )
        }))
        .unwrap_or_else(|panic| Err(SessionError::Load(panic_text(&panic))));
        match reopened {
            Ok(_) => Ok((reloaded, errors, true)),
            Err(e) => {
                errors.push(format!("reopening: {e}"));
                rollback(self);
                Ok((reloaded, errors, false))
            }
        }
    }

    /// Lets go of the viewer and its device (stdin closed).
    pub fn shutdown(&mut self) {
        self.app = None;
        self.buffer = None;
        self.open = None;
        self.gpu = None;
    }
}

/// The last frame's GPU time per pass (and the recent frames' totals); `timestamps` is false when the GPU has no
/// timestamp queries.
pub fn performance(app: &mut App) -> Result<crate::ui::PerformanceView, SessionError> {
    let Some(renderer) = app.renderer.as_mut() else {
        return Err(SessionError::NotOpen);
    };
    if let Some(timing) = renderer.timing.as_mut() {
        timing.finish(&renderer.gpu.device);
    }
    Ok(renderer.performance_view())
}

/// Places the main and/or free camera, from the fields each given object names; returns the cameras after.
pub(crate) fn set_camera(
    app: &mut App,
    source: Source,
    main: Option<&serde_json::Map<String, serde_json::Value>>,
    free: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Result<(crate::camera::OrbitCamera, crate::camera::FreeCamera), SessionError> {
    // Both sides are validated before either is placed: a refused free camera must not move the main one, and a
    // playing timeline, which drops the main camera's edits, refuses both.
    if main.is_some() && app.timeline_playing() {
        return Err(SessionError::Playing {
            what: "the main camera",
        });
    }
    let (camera, free_camera) = camera_targets(app, main, free)?;
    if main.is_some() {
        app.place_camera(source.clone(), camera);
    }
    if free.is_some() {
        app.place_free_camera(source, free_camera);
    }
    Ok(app.cameras())
}

/// What `reload` did.
fn reload_report(
    cooked: Option<crate::cook::Report>,
    reloaded: Vec<String>,
    errors: Vec<String>,
    reopened: bool,
    demo: DemoId,
    frame: u64,
) -> ReloadReport {
    ReloadReport {
        cooked,
        reloaded,
        errors,
        reopened,
        demo: Some(demo.key()),
        frame,
    }
}

/// The changed editable resources, with every changed scene validated, whichever package's it is; `false` when
/// one does not parse (nothing may then be committed or cooked).
fn changed_content() -> (Vec<crate::resources::Content>, Vec<String>, bool) {
    let (content, mut errors) = crate::resources::content_candidates();
    let mut ok = true;
    for candidate in &content {
        let Some(scene) = crate::scene::SceneId::from_resource(&candidate.id) else {
            continue;
        };
        let key = &candidate.id;
        match std::str::from_utf8(&candidate.bytes) {
            Ok(source) => {
                if let Err(e) = crate::scene::check_source(scene, source) {
                    errors.push(format!("{key}: {e:#}"));
                    ok = false;
                }
            }
            Err(e) => {
                errors.push(format!("{key}: {e}"));
                ok = false;
            }
        }
    }
    // A text table that has not loaded yet must not load a broken file after this reload commits it.
    for candidate in content
        .iter()
        .filter(|candidate| candidate.source.ends_with(".ftl"))
    {
        if let Err(e) = crate::i18n::validate_resource(&candidate.id, &candidate.bytes) {
            errors.push(e);
            ok = false;
        }
    }
    (content, errors, ok)
}

/// `SETTLE_FRAMES` frames of `app`, with a panic (a shader or scene that does not compile) turned into an error
/// instead of taking the session down.
fn settle_checked(app: &mut App, buffer: &wgpu::Buffer) -> Result<(), SessionError> {
    let settled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        snapshot::settle(app, buffer, snapshot::SETTLE_FRAMES)
    }));
    match settled {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => Err(SessionError::Load(format!("settling the scene: {e:#}"))),
        Err(panic) => Err(SessionError::Load(format!(
            "settling the scene: {}",
            panic_text(&panic)
        ))),
    }
}

/// A panic payload as text.
fn panic_text(panic: &(dyn std::any::Any + Send)) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "unknown panic".into())
}

/// The scene area (`name` None or `viewport`), or the named view, cropped from `frame` (`size`), the last frame
/// `app` drew.
pub fn crop_view(
    app: &App,
    frame: &[u8],
    size: [u32; 2],
    name: Option<&str>,
) -> Result<Image, SessionError> {
    let rect = view_crop_rect(app, name)?;
    Ok(crop(frame, size, rect))
}

/// The part of the frame `name` is: the scene area (`None` or `viewport`), or the named view's rectangle.
fn view_crop_rect(app: &App, name: Option<&str>) -> Result<[u32; 4], SessionError> {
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
pub fn check_view(app: &App, name: &str) -> Result<(), SessionError> {
    if name == "viewport" || view_rect(app, name).is_some() {
        return Ok(());
    }
    Err(SessionError::UnknownView {
        view: name.to_string(),
        known: view_names(app),
    })
}

/// The inspector's key for `<node>.<resource>`, once the frame graph has both and the inspector can show it.
fn inspect_key(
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
/// so `app` renders once with it (`App::render_state` adds it to whatever that render draws) and reads it, then
/// once without it, so its next frame is as it was (`readback`, if given, is drawn into, and the caller puts it
/// back). Two renders, never presented: they advance the
/// viewer's history, and its frame count by two.
pub fn inspect_image(
    app: &mut App,
    readback: Option<&wgpu::Buffer>,
    investigation: &'static dyn Investigation,
    node: &str,
    resource: &str,
) -> Result<Image, SessionError> {
    let key = inspect_key(investigation, node, resource)?;
    app.inspecting = Some(key);
    let drawn = app.render(readback);
    app.inspecting = None;
    app.frames += 1;
    let image = if drawn.is_ok() {
        app.renderer()
            .read_inspection(crate::feature::graph::INSPECTOR)
    } else {
        None
    };
    let _ = app.render(readback);
    app.frames += 1;
    drawn.map_err(|e| SessionError::Load(format!("drawing the inspector: {e:#}")))?;
    let (rgba, size) = image
        .ok_or_else(|| SessionError::Io("the inspector drew nothing for that resource".into()))?;
    Ok(Image {
        rgba,
        size,
        rect: None,
        frame: size,
    })
}

/// The pixel rectangle of the frame view `name`.
fn view_rect(app: &App, name: &str) -> Option<[u32; 4]> {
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
fn view_names(app: &App) -> Vec<String> {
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
fn crop(rgba: &[u8], size: [u32; 2], rect: [u32; 4]) -> Image {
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

/// Applies `values` to `app` as the dock does: each key is resolved and range-checked (`resolve_values`), then set
/// through `App::set_value` (the dock's own path), and every input key is read back.
pub(crate) fn apply_values(
    app: &mut App,
    source: Source,
    map: &serde_json::Map<String, serde_json::Value>,
) -> Result<serde_json::Map<String, serde_json::Value>, SessionError> {
    // A playing timeline draws its own shot: a value set now would not show.
    if app.timeline_playing() {
        return Err(SessionError::Playing { what: "the values" });
    }
    let resolved = resolve_values(map)?;
    for (channel, number) in &resolved {
        app.set_value(source.clone(), channel, *number);
    }
    let mut read_back = serde_json::Map::new();
    for key in map.keys() {
        let value = app
            .model
            .shot()
            .try_get_scoped(key)
            .map(|value| value.to_json())
            .unwrap_or(serde_json::Value::Null);
        read_back.insert(key.clone(), value);
    }
    Ok(read_back)
}

/// The main and free cameras `main` and `free` name, each over the one `app` shows (both checked, neither placed).
pub fn camera_targets(
    app: &App,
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
