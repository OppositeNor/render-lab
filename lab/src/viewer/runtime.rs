//! The viewer runtime. Desktop frames follow the clock. A stepped viewer retains its
//! offscreen frame until a client asks for another one.

use super::*;
use crate::investigation::Investigation;
use crate::remote::live::RemoteControl;
use anyhow::Context;
use query::*;
use view::offscreen::Offscreen;

/// Keep the previous viewer current if loading its replacement fails or unwinds.
struct RestoreInvestigation(Option<&'static dyn Investigation>);

impl Drop for RestoreInvestigation {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            investigation::set(previous);
        }
    }
}

/// The demonstration a session has open.
struct Open {
    investigation: &'static dyn Investigation,
    package: &'static str,
    demo: DemoId,
    ui_scale: f32,
}

#[derive(Default)]
pub struct Runtime {
    pub(super) app: Option<Viewer>,
    pub(crate) remote: RemoteControl,
    gpu: Option<Gpu>,
    offscreen: Option<Offscreen>,
    open: Option<Open>,
    /// Stepped RPC counts the settle, explicit steps and the historical inspection cost.
    frames: u64,
}

pub(crate) type Exit = (ViewerExit, Volume, crate::config::ViewerLayout);

impl Runtime {
    pub(crate) fn desktop(windowed: bool) -> Result<Self> {
        let mut runtime = Self::default();
        if !windowed {
            let gpu = Gpu::new(gpu::instance(None), None)
                .context("opening a GPU device without a window")?;
            eprintln!("GPU: {} · headless", gpu.info.name);
            runtime.gpu = Some(gpu);
        }
        Ok(runtime)
    }

    #[cfg(test)]
    pub(crate) fn for_rpc_test(app: Viewer) -> Self {
        Self {
            app: Some(app),
            ..Default::default()
        }
    }

    /// Each viewer returns its settings to the homepage. Connections and pending calls
    /// survive the transition, while the viewer and its surface are dropped here.
    pub(crate) fn run_clocked(
        &mut self,
        event_loop: Option<&mut EventLoop<()>>,
        mut options: ViewerOptions,
    ) -> Result<Exit> {
        if event_loop.is_none() {
            options.audio = None;
        }
        let app = Viewer::new(options)?;
        if let Some(events) = event_loop {
            return self.run_window(events, app);
        }
        let gpu = self.gpu().map_err(|e| anyhow::anyhow!("{e}"))?;
        self.app = Some(app);
        let result = self.draw_until_exit(&gpu);
        self.finish(result)
    }

    pub(super) fn run_window(
        &mut self,
        event_loop: &mut EventLoop<()>,
        app: Viewer,
    ) -> Result<Exit> {
        self.app = Some(app);
        event_loop.set_control_flow(ControlFlow::Poll);
        let result = event_loop.run_app_on_demand(self).map_err(Into::into);
        self.finish(result)
    }

    fn finish(&mut self, result: Result<()>) -> Result<Exit> {
        let mut app = self.app.take().expect("running viewer");
        app.stop_audio();
        result?;
        if let Some(e) = app.error.take() {
            return Err(e);
        }
        if let Some(test) = app.autotest.take()
            && !test.finish()?
        {
            anyhow::bail!("viewer autotest failed; see {}", test.report().display());
        }
        Ok((app.exit, app.model.narration(), app.model.layout()))
    }

    /// The clock drives a surface-free viewer at the desktop's redraw cadence.
    fn draw_until_exit(&mut self, gpu: &Gpu) -> Result<()> {
        const FRAME: std::time::Duration = std::time::Duration::from_millis(16);
        let app = self.app.as_mut().expect("running viewer");
        let size = [app.options.width.max(64), app.options.height.max(64)];
        let scene = investigation::current().demo_scene(app.model.shot().demo);
        let mut loading = Loading::start(investigation::current(), gpu.clone(), scene, size);
        let mut renderer = loop {
            if let Some(renderer) = loading.poll() {
                break renderer?;
            }
            app.poll_loading(&mut self.remote);
            if app.leaving {
                return Ok(());
            }
            std::thread::sleep(FRAME);
        };
        renderer.ui_scale = app.options.ui_scale;
        app.renderer = Some(renderer);
        app.clock.start(Instant::now(), app.model.timeline_frame());
        while !app.leaving {
            let started = Instant::now();
            app.redraw_served(&mut self.remote)?;
            std::thread::sleep(FRAME.saturating_sub(started.elapsed()));
        }
        Ok(())
    }

    /// The investigation and package open, if one is.
    pub fn investigation(&self) -> Option<&'static dyn Investigation> {
        self.open
            .as_ref()
            .map(|open| open.investigation)
            .or_else(|| self.app.as_ref().map(|_| investigation::current()))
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
        self.replace_viewer(investigation, demo, || {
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
            let (mut app, size) = Offscreen::load(gpu.clone(), options, Some(demo.key()))
                .map_err(|e| SessionError::Load(format!("{e:#}")))?;
            // The client asks for `reload`; the desktop's live shader watch would put a notice over the frame.
            app.set_auto_reload(false);
            let state = app.default_state(demo);
            app.apply_scripted(Change::ResetShot(Box::new(state)));
            if let Some((values, camera, free_camera)) = saved {
                let parts = Change::SetShotParts {
                    values,
                    camera,
                    free_camera,
                };
                app.apply_scripted(parts);
                if free_camera.on {
                    app.place_free_camera(Source::Script, free_camera);
                }
            }
            // `perf` reports per-pass GPU times; no panel has to be open for the RPC session.
            app.set_measure_timing(true);
            let view = Offscreen::new(&gpu, size);
            // The same settle the snapshot pages give a still view: its history fills and its interface eases in,
            // so the first `read` is the frame `viewer:<demo>` shows.
            settle_checked(&mut app, &view.buffer)?;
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
                frame: script::SETTLE_FRAMES as u64,
                instance: app.demo_instance(),
            };
            Ok((app, view, info))
        })
    }

    /// Scene workers need the candidate investigation while loading. Keep the previous viewer
    /// and restore its investigation if loading or settling fails.
    fn replace_viewer(
        &mut self,
        investigation: &'static dyn Investigation,
        demo: DemoId,
        prepare: impl FnOnce() -> Result<(Viewer, Offscreen, OpenInfo), SessionError>,
    ) -> Result<OpenInfo, SessionError> {
        let mut restore = RestoreInvestigation(self.investigation());
        investigation::set(investigation);
        let (app, view, info) = prepare()?;
        self.frames = info.frame;
        self.app = Some(app);
        self.offscreen = Some(view);
        self.open = Some(Open {
            investigation,
            package: info.package,
            demo,
            ui_scale: info.ui_scale,
        });
        restore.0 = None;
        Ok(info)
    }

    fn parts(&mut self) -> Result<(&mut Viewer, &Offscreen), SessionError> {
        self.app
            .as_mut()
            .zip(self.offscreen.as_ref())
            .ok_or(SessionError::NotOpen)
    }

    /// Draw one frame for each explicit step, with the same fixed clock as a snapshot.
    pub fn step(&mut self, frames: u32) -> Result<u64, SessionError> {
        let (app, view) = self.parts()?;
        for _ in 0..frames {
            view.draw(app)
                .map_err(|e| SessionError::Load(format!("drawing: {e:#}")))?;
        }
        self.frames += u64::from(frames);
        Ok(self.frames)
    }

    pub fn read_frame(&mut self) -> Result<Image, SessionError> {
        let (app, view) = self.parts()?;
        Ok(view.read(app))
    }

    pub fn read_view(&mut self, name: Option<&str>) -> Result<Image, SessionError> {
        let (app, view) = self.parts()?;
        let rect = view_crop_rect(app, name)?;
        Ok(crop(&view.read(app).rgba, view.size, rect))
    }

    /// The inspector's image of `<node>.<resource>` right after `node` (`inspect_image`): one render of the main
    /// view's scene, which advances the session's history; its frame count moves by two (`INSPECT_FRAMES`).
    pub fn read_resource(&mut self, node: &str, resource: &str) -> Result<Image, SessionError> {
        let investigation = self
            .open
            .as_ref()
            .map(|o| o.investigation)
            .ok_or(SessionError::NotOpen)?;
        // The target is checked first: a read refused for it counts no frame.
        inspect_key(investigation, node, resource)?;
        let (app, _) = self.parts()?;
        let image = inspect_image(app, investigation, node, resource);
        // The session's answers keep counting two frames a read (`INSPECT_FRAMES`), so they do not change.
        self.frames += INSPECT_FRAMES;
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
    pub(crate) fn app_mut(&mut self) -> Result<&mut Viewer, SessionError> {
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
        let size = self.offscreen.as_ref().ok_or(SessionError::NotOpen)?.size;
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
        let rollback = || {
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
        };
        if !errors.is_empty() {
            rollback();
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
                rollback();
                Ok((reloaded, errors, false))
            }
        }
    }

    /// Lets go of the viewer and its device (stdin closed).
    pub fn shutdown(&mut self) {
        self.app = None;
        self.offscreen = None;
        self.open = None;
        self.gpu = None;
    }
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
fn settle_checked(app: &mut Viewer, buffer: &wgpu::Buffer) -> Result<(), SessionError> {
    let settled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        script::wait_frames(app, buffer, script::SETTLE_FRAMES)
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

/// The frames an inspector read counts in the session's answers (`frame`): the two viewer frames it once drew,
/// kept so that the answers do not change.
const INSPECT_FRAMES: u64 = 2;

mod effects;
mod remote;
mod viewer;
mod window;
pub(crate) use viewer::Viewer;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusing_an_unknown_demo_preserves_the_open_viewer_and_frame_count() {
        let investigation = crate::values::tests::test_investigation();
        investigation::scoped(investigation, || {
            let mut runtime = Runtime::for_rpc_test(Viewer::for_clock_test());
            let instance = runtime.app.as_ref().unwrap().demo_instance();
            runtime.frames = 17;
            assert!(matches!(
                runtime.open(investigation, Some("no-such-demo"), 320, 180, 1.0),
                Err(SessionError::UnknownDemo { .. })
            ));
            assert_eq!(runtime.frames, 17);
            assert_eq!(runtime.app.as_ref().unwrap().demo_instance(), instance);
        });
    }

    #[test]
    fn a_load_failure_after_demo_selection_keeps_the_previous_viewer_current() {
        use crate::values::tests::Test;
        // A byte beside each zero-sized test investigation gives the two distinct addresses.
        static PAIR: [(u8, Test); 2] = [(0, Test), (1, Test)];
        let previous: &dyn Investigation = &PAIR[0].1;
        let candidate: &dyn Investigation = &PAIR[1].1;
        investigation::with_test_current(previous, || {
            let mut runtime = Runtime::for_rpc_test(Viewer::for_clock_test());
            let instance = runtime.app.as_ref().unwrap().demo_instance();
            runtime.frames = 17;
            runtime.open = Some(Open {
                investigation: previous,
                package: "test",
                demo: previous.demos()[0],
                ui_scale: 1.0,
            });
            let demo = candidate.demos()[0];
            let result = runtime.replace_viewer(candidate, demo, || {
                assert!(std::ptr::addr_eq(investigation::current(), candidate));
                Err(SessionError::Load("scene preparation failed".into()))
            });
            assert!(matches!(result, Err(SessionError::Load(_))));
            assert!(std::ptr::addr_eq(investigation::current(), previous));
            assert_eq!(runtime.package(), Some("test"));
            assert!(std::ptr::addr_eq(
                runtime.investigation().unwrap(),
                previous
            ));
            assert_eq!(runtime.frames, 17);
            assert_eq!(runtime.app.as_ref().unwrap().demo_instance(), instance);
        });
    }
}
