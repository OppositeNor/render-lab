//! The homepage's window, its event loop, and the viewer it opens and comes
//! back from.

use super::*;
use std::ops::ControlFlow as Transition;

pub(super) struct Surface {
    pub(super) window: Arc<Window>,
    pub(super) surface: wgpu::Surface<'static>,
    pub(super) config: wgpu::SurfaceConfiguration,
    pub(super) backdrop: Backdrop,
    pub(super) painter: Painter,
}

/// The homepage's window, for one run of the event loop.
pub(super) struct HomeApp<'a> {
    pub(super) home: &'a mut Home,
    remote: &'a mut crate::remote::live::RemoteControl,
    pub(super) options: &'a HomeOptions,
    pub(super) size: PhysicalSize<u32>,
    pub(super) surface: Option<Surface>,
    pub(super) events: Vec<egui::Event>,
    pub(super) cursor: Pos2,
    pub(super) started: Instant,
    /// Whether the window is fullscreen now; it follows `Home::fullscreen`.
    pub(super) shown_fullscreen: bool,
    /// F11: save the next presented frame (`readback::screenshot`).
    pub(super) screenshot: bool,
    navigate: Option<Navigate>,
    pub(super) error: Option<anyhow::Error>,
    /// The sound of a control being clicked.
    pub(super) click: &'a mut Option<AudioPlayer>,
    /// The music, and the volume it plays at now; it follows `Home::applied`.
    pub(super) music: &'a mut Option<AudioPlayer>,
}

impl HomeApp<'_> {
    pub(super) fn open(&mut self, event_loop: &ActiveEventLoop) {
        if self.surface.is_some() || self.error.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title("Render Lab")
            .with_inner_size(self.size)
            .with_fullscreen(fullscreen_mode(self.home.model.applied().fullscreen));
        let result = (|| -> Result<Surface> {
            let crate::window::Opened {
                window,
                surface,
                gpu,
                config,
            } = crate::window::open(event_loop, attributes)?;
            let format = config.format;
            let painter = Painter::new(&gpu.device, format);
            let backdrop = Backdrop::new(gpu, [config.width, config.height], format, false)?;
            Ok(Surface {
                window,
                surface,
                config,
                backdrop,
                painter,
            })
        })();
        match result {
            Ok(s) => {
                if self.home.model.settings().trial.is_none() {
                    self.started = Instant::now();
                }
                self.shown_fullscreen = self.home.model.applied().fullscreen;
                // The new window draws with a new egui context: textures of the last one are gone.
                self.home.view.icons.clear();
                self.surface = Some(s);
            }
            Err(e) => {
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    pub(super) fn scale(&self) -> f32 {
        let size = self
            .surface
            .as_ref()
            .map_or(self.size, |s| s.window.inner_size());
        canvas_for(size.width.max(1), size.height.max(1), self.options.ui_scale).0
    }

    pub(super) fn redraw(&mut self, event_loop: &ActiveEventLoop) {
        let Some(s) = self.surface.as_mut() else {
            return;
        };
        let frame = match s.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                s.surface.configure(&s.backdrop.gpu().device, &s.config);
                return;
            }
            _ => return,
        };
        // Remote control follows the setting (or `--remote`); an agent's calls run before the page is drawn.
        let view = frame.texture.create_view(&Default::default());
        let events = std::mem::take(&mut self.events);
        let time = self.started.elapsed().as_secs_f32();
        // The frame a screenshot is taken of shows no popup.
        self.home.view.popups.hidden = self.screenshot;
        let enabled = |home: &Home| self.options.remote.unwrap_or(home.model.applied().remote);
        let (choice, agent) = self.remote.home_frame(enabled(self.home), || {
            let choice = s.painter.paint(
                &mut s.backdrop,
                PageTarget {
                    view: &view,
                    size: [s.config.width, s.config.height],
                },
                PageInput {
                    ui_scale: self.options.ui_scale,
                    events,
                    time,
                },
                self.home,
                None,
            );
            (enabled(self.home), choice)
        });
        let choice = choice.or_else(|| self.home.send(HomeMsg::Open(agent?)));
        if let Some(text) = self.home.view.clipboard.take() {
            let message = if crate::platform::clipboard::copy(&text) {
                tr("packages-copy_ok")
            } else {
                tr("packages-copy_error")
            };
            self.home
                .view
                .popups
                .push(Popup::new(tr("packages-integrations"), message).closing_after(4.0));
        }
        if self.home.view.take_click()
            && let Some(click) = self.click.as_mut()
        {
            click.play_from(0.0);
        }
        if std::mem::take(&mut self.screenshot) {
            let gpu = s.backdrop.gpu();
            let saved = crate::readback::screenshot(
                &gpu.device,
                &gpu.queue,
                &frame.texture,
                &self.options.manifest_dir,
            );
            self.home.view.popups.push(Popup::screenshot(&saved));
        }
        for action in self.home.view.popups.take_actions() {
            popup::perform(action);
        }
        s.window.pre_present_notify();
        s.backdrop.gpu().queue.present(frame);
        // Settings being tried or put back.
        if self.shown_fullscreen != self.home.model.applied().fullscreen {
            self.shown_fullscreen = self.home.model.applied().fullscreen;
            s.window
                .set_fullscreen(fullscreen_mode(self.shown_fullscreen));
        }
        if let Some(volume) = self.home.view.music.take() {
            // FFplay takes a volume when it starts: the loop starts again at the new one.
            if let Some(m) = self.music.as_mut() {
                m.set_gain(volume.gain());
                m.play_from(0.0);
            }
        }
        if let Some(c) = choice {
            self.navigate = Some(c);
            // The windowed size, for the next window; a fullscreen one fills the screen anyway.
            if !self.shown_fullscreen {
                self.size = s.window.inner_size();
            }
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for HomeApp<'_> {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        // A run on a reused event loop starts here; `resumed` may not follow.
        if cause == StartCause::Init {
            self.open(event_loop);
        }
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.open(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let scale = self.scale();
        match event {
            WindowEvent::CloseRequested => {
                self.navigate = self.home.send(HomeMsg::Choose(Choice::Quit));
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(s) = self.surface.as_mut() {
                    s.config.width = size.width.max(1);
                    s.config.height = size.height.max(1);
                    s.surface.configure(&s.backdrop.gpu().device, &s.config);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = pos2(position.x as f32 / scale, position.y as f32 / scale);
                self.events.push(egui::Event::PointerMoved(self.cursor));
            }
            WindowEvent::CursorLeft { .. } => self.events.push(egui::Event::PointerGone),
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(button) = crate::window::pointer_button(button) {
                    self.events.push(egui::Event::PointerButton {
                        pos: self.cursor,
                        button,
                        pressed: state == ElementState::Pressed,
                        modifiers: Default::default(),
                    });
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.events
                    .push(crate::window::wheel_event(delta, scale, Default::default()).0);
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                match event.physical_key {
                    // Esc: from the selection page to the title; on the title, quit.
                    PhysicalKey::Code(KeyCode::Escape) => {
                        if let Some(to) = self.home.send(HomeMsg::Back) {
                            self.navigate = Some(to);
                            event_loop.exit();
                        }
                    }
                    // Saved when the next frame is presented.
                    PhysicalKey::Code(KeyCode::F11) => self.screenshot = true,
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => self.redraw(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(s) = &self.surface {
            s.window.request_redraw();
        }
    }
}

/// The homepage's music and the sound of its controls (packages/render_lab/assets/audio/README.md); the
/// lab is silent without them or without FFplay.
pub(super) const MUSIC: &str = "render_lab.audio/music";
pub(super) const CLICK: &str = "render_lab.audio/click";
/// The title page's language button.
pub(super) const GLOBE: &str = "render_lab.icon/globe";

/// The homepage, then whatever it opens, until it quits or a window is closed.
pub fn run(options: HomeOptions) -> Result<()> {
    let windowed = options.window != crate::window::WindowMode::Headless;
    let mut event_loop = windowed.then(EventLoop::new).transpose()?;
    let mut viewer = viewer::Runtime::desktop(windowed)?;
    let mut home = Home::new(options.manifest_dir.clone(), options.config_path.clone());
    let mut size = PhysicalSize::new(options.width, options.height);
    // The main theme's music plays while the homepage is shown, not in a demonstration or a video.
    let mut music = windowed
        .then(|| AudioPlayer::new(resources::get(MUSIC).path(), &options.manifest_dir))
        .flatten()
        .map(|m| m.looping(2.0));
    // So are its clicks. The player outlives each page, so the click that opens the viewer is heard.
    let mut click = windowed
        .then(|| AudioPlayer::new(resources::get(CLICK).path(), &options.manifest_dir))
        .flatten();
    let mut next = None;
    let mut started = Instant::now();
    loop {
        let to = if let Some(request) = next.take() {
            // An agent leaving one viewer can open the next without a homepage window.
            home.send(HomeMsg::Open(request)).expect("open navigates")
        } else if let Some(events) = event_loop.as_mut() {
            // Each turn shows the homepage until it chooses, then opens the choice; coming back shows it again.
            let heard_music = home.model.applied().music;
            if let Some(m) = music.as_mut() {
                m.set_gain(heard_music.gain());
                m.play_from(0.0);
            }
            events.set_control_flow(ControlFlow::Poll);
            let mut app = HomeApp {
                home: &mut home,
                remote: &mut viewer.remote,
                options: &options,
                size,
                surface: None,
                events: Vec::new(),
                cursor: Pos2::ZERO,
                started,
                shown_fullscreen: false,
                screenshot: false,
                navigate: None,
                error: None,
                click: &mut click,
                music: &mut music,
            };
            events.run_app_on_demand(&mut app)?;
            if let Some(e) = app.error.take() {
                return Err(e);
            }
            let to = app
                .navigate
                .take()
                .unwrap_or_else(|| Navigate::user(Choice::Quit));
            size = app.size;
            started = app.started;
            drop(app);
            if let Some(m) = music.as_mut() {
                m.stop();
            }
            to
        } else {
            let enabled = options.remote.unwrap_or(home.model.applied().remote);
            let (_, request) = viewer.remote.home_frame(enabled, || (enabled, None::<()>));
            std::thread::sleep(std::time::Duration::from_millis(16));
            next = request;
            continue;
        };
        let Transition::Continue(request) = open(
            to,
            &mut viewer,
            event_loop.as_mut(),
            &mut home,
            &options,
            size,
        ) else {
            return Ok(());
        };
        next = request;
    }
}

/// The viewer's options for what the homepage chose, with the settings in
/// use (the investigation becomes the current one); None for Quit. A timeline
/// is in its own language; the demonstrations are in the homepage's.
pub(super) fn viewer_options(
    choice: Choice,
    home: &Home,
    options: &HomeOptions,
    size: PhysicalSize<u32>,
) -> Option<ViewerOptions> {
    let (investigation, timeline, audio, start_frame, locale) = match choice {
        Choice::Quit | Choice::Restart => return None,
        Choice::Watch {
            investigation,
            timeline,
            start_frame,
            ..
        } => (
            investigation,
            Some(options.manifest_dir.join(&timeline.path)),
            Some(options.manifest_dir.join(&timeline.narration)),
            start_frame,
            None,
        ),
        Choice::Explore { investigation } | Choice::Feature { investigation, .. } => (
            investigation,
            None,
            None,
            0,
            Some(home.model.applied().language),
        ),
    };
    let tab = match choice {
        Choice::Feature { feature, .. } => {
            feature.label().map(|_| crate::ui::DockTab(feature.id()))
        }
        _ => None,
    };
    investigation::set(investigation);
    Some(ViewerOptions {
        timeline,
        audio,
        manifest_dir: options.manifest_dir.clone(),
        ui_scale: options.ui_scale,
        autotest: None,
        width: size.width,
        height: size.height,
        locale,
        start_frame,
        fullscreen: home.model.applied().fullscreen,
        narration: home.model.applied().narration,
        tab,
        demo: None,
        layout: home.model.applied().layout,
        settings: home.model.settings().path.clone(),
    })
}

/// Run a viewer, then return to Home or deliver the next agent request.
fn open(
    to: Navigate,
    viewer: &mut viewer::Runtime,
    event_loop: Option<&mut EventLoop<()>>,
    home: &mut Home,
    options: &HomeOptions,
    size: PhysicalSize<u32>,
) -> Transition<(), Option<AgentOpen>> {
    let Navigate {
        source,
        choice,
        demo,
    } = to;
    log::debug!("home navigation from {source:?}");
    if let Choice::Restart = choice {
        narration::restart();
        return Transition::Break(());
    }
    let Some(mut viewer_options) = viewer_options(choice, home, options, size) else {
        return Transition::Break(());
    };
    viewer_options.demo = demo;
    let exit = viewer.run_clocked(event_loop, viewer_options);
    let failed = exit.as_ref().err().map(|e| format!("{e:#}"));
    let next = viewer.remote.left_viewer(failed.as_deref());
    if options.window == crate::window::WindowMode::Headless
        && let Some(why) = failed.as_deref()
    {
        log::warn!("the headless viewer failed: {why}");
    }
    if finish(exit, home) {
        Transition::Continue(next)
    } else {
        Transition::Break(())
    }
}

/// After the viewer: the settings it changed kept, and whether to go on (false to quit).
pub(super) fn finish(
    exit: Result<(ViewerExit, Volume, crate::config::ViewerLayout)>,
    home: &mut Home,
) -> bool {
    // A timeline in another language switched the text; the homepage keeps its own.
    i18n::set(home.model.applied().language);
    let exit = exit.map(|(exit, narration, layout)| {
        home.send(HomeMsg::Returned(narration, Box::new(layout)));
        exit
    });
    match exit {
        Ok(ViewerExit::Back) => {}
        Ok(ViewerExit::Closed) => return false,
        // Show what went wrong on the selection page instead of quitting.
        Err(e) => {
            home.send(HomeMsg::ViewerError(format!("{e:#}")));
        }
    }
    true
}
