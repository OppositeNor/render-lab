//! The runtime owns this state for the lifetime of one open viewer.

use crate::viewer::*;

pub(crate) struct Viewer {
    pub(in crate::viewer) options: ViewerOptions,
    /// What the user and agents change (model.rs); only `update` writes it.
    pub(in crate::viewer) model: Model,
    /// The window's view: its surface and what the last frames drew there (view/window.rs).
    pub(in crate::viewer) window: WindowView,
    pub(in crate::viewer) renderer: Option<Renderer>,
    /// The loaded timeline: content, set once when the viewer opens (the model's `TimelineFacts` are its).
    pub(in crate::viewer) timeline: Option<Timeline>,
    /// The wall clock: the frame's step, the playing timeline's anchor, the skip notice, the frame times.
    pub(in crate::viewer) clock: ClockController,
    /// The last live reload of the shaders: what it says, whether it failed,
    /// and when (a success shows for a few seconds, a failure until fixed).
    pub(in crate::viewer) shader_reload: Option<(String, bool, Instant)>,
    pub(in crate::viewer) audio: Option<crate::audio::AudioPlayer>,
    /// Who moved the cameras, or started the playback, since an agent's animations last looked (src/rpc/animate.rs).
    pub(in crate::viewer) moved: msg::Moved,
    /// What the keyboard and the pointer hold between events.
    pub(in crate::viewer) input: InputController,
    pub(in crate::viewer) autotest: Option<Box<dyn ViewerTest>>,
    /// Measure the frame's GPU time per pass even when no panel asks for it (the RPC session's `perf`).
    pub(in crate::viewer) measure_timing: bool,
    /// The checkout's shaders watched for live reload (the desktop's; an RPC session reloads when asked).
    pub(in crate::viewer) watcher: ShaderWatcher,
    pub(in crate::viewer) exit: ViewerExit,
    /// The Home button was pressed: the event loop exits after this frame.
    pub(in crate::viewer) leaving: bool,
    /// Messages over the viewer (src/popup.rs), such as where a screenshot went.
    pub(in crate::viewer) popups: Popups,
    pub(in crate::viewer) error: Option<anyhow::Error>,
    /// The viewer's features (src/feature/): each one's state.
    pub(in crate::viewer) features: crate::feature::Features,
    /// Opened on a tab (`ViewerOptions::tab`): its feature is told so once the scene can set up a view.
    pub(in crate::viewer) tab_opening: bool,
}

impl Viewer {
    pub(in crate::viewer) fn new(options: ViewerOptions) -> Result<Viewer> {
        let timeline = options
            .timeline
            .as_ref()
            .map(|p| Timeline::load(p))
            .transpose()?;
        crate::i18n::set(
            options
                .locale
                .or(timeline.as_ref().map(|t| t.locale))
                .unwrap_or_default(),
        );
        // The autotest checks the camera, so it opens straight on the shot.
        let glide = options.autotest.is_none();
        Self::with_timeline(
            options,
            timeline,
            |state| {
                let scene = investigation::current().demo_scene(state.demo);
                glide.then(|| Intro::random().fit(state.camera, |c| scene.camera_clear(c.eye())))
            },
            || crate::feature::Features::new(investigation::current()),
        )
    }

    pub(in crate::viewer) fn with_timeline(
        options: ViewerOptions,
        timeline: Option<Timeline>,
        intro: impl FnOnce(&ShotState) -> Option<crate::animation::IntroMove>,
        features: impl FnOnce() -> crate::feature::Features,
    ) -> Result<Viewer> {
        let autotest = Self::autotest_of(&options)?;
        let audio = Self::narration_player(&options);
        let narration = options.narration;
        // A timeline opens on its first frame, paused; the autotest starts in the free demonstrations.
        let start_in_timeline = timeline.is_some() && autotest.is_none();
        let (start_frame, state) = Self::opening(&options, timeline.as_ref(), start_in_timeline);
        let tab_opening = options.tab.is_some();
        // The autotest moves a playing timeline on one frame per redraw.
        let mut clock = ClockController::new(Instant::now(), start_frame);
        clock.set_frame_by_frame(autotest.is_some());
        let features = features();
        let model = Model::new(
            model::Opening {
                features: crate::feature::Models::new(&features),
                intro: intro(&state),
                shot: state,
                timeline: timeline.as_ref().map(model::TimelineFacts::of),
                timeline_frame: start_frame,
                timeline_mode: start_in_timeline,
                narration,
                tab: options.tab.unwrap_or_default(),
                layout: options.layout,
            },
            NEXT_DEMO_INSTANCE.fetch_add(1, Ordering::Relaxed),
        );
        Ok(Viewer {
            options,
            model,
            window: WindowView::new(timeline.as_ref()),
            renderer: None,
            timeline,
            clock,
            shader_reload: None,
            audio,
            moved: Default::default(),
            input: InputController::default(),
            autotest,
            measure_timing: false,
            watcher: ShaderWatcher::new(),
            exit: ViewerExit::Closed,
            leaving: false,
            popups: Popups::default(),
            error: None,
            features,
            tab_opening,
        })
    }

    /// The timeline's frame the viewer opens on, and the state it shows: that frame's, when it opens in the
    /// timeline, else the demonstration the options name (or the first).
    fn opening(
        options: &ViewerOptions,
        timeline: Option<&Timeline>,
        start_in_timeline: bool,
    ) -> (u64, ShotState) {
        let start_frame = timeline.map_or(0, |t| {
            options.start_frame.min(t.total_frames.saturating_sub(1))
        });
        let state = match (timeline, start_in_timeline) {
            (Some(t), true) => t.state_at(start_frame),
            _ => ShotState::for_demo(
                options
                    .demo
                    .unwrap_or_else(|| investigation::current().demos()[0]),
            ),
        };
        (start_frame, state)
    }

    /// The investigation's viewer autotest, when the options ask for one (an error when it has none).
    fn autotest_of(options: &ViewerOptions) -> Result<Option<Box<dyn ViewerTest>>> {
        let autotest = match options.autotest.clone() {
            Some(report) => Some(investigation::current().viewer_test(report).ok_or_else(
                || {
                    anyhow::anyhow!(
                        "{} has no viewer autotest",
                        investigation::current().title()
                    )
                },
            )?),
            None => None,
        };
        Ok(autotest)
    }

    /// The narration's player, at the viewer's volume, when the timeline has a narration.
    fn narration_player(options: &ViewerOptions) -> Option<crate::audio::AudioPlayer> {
        let mut audio = options
            .audio
            .clone()
            .and_then(|a| crate::audio::AudioPlayer::new(a, &options.manifest_dir));
        if let Some(a) = audio.as_mut() {
            a.set_gain(options.narration.gain());
        }
        audio
    }

    /// What the user and agents change: read it here and send changes through `update`.
    pub fn model(&self) -> &Model {
        &self.model
    }

    pub(crate) fn loaded_renderer(&self) -> Option<&Renderer> {
        self.renderer.as_ref()
    }

    pub(crate) fn leaving(&self) -> bool {
        self.leaving
    }

    pub fn renderer(&self) -> &Renderer {
        self.renderer.as_ref().expect("renderer")
    }

    /// Measures the frame's GPU time per pass from now on, even when no panel asks for it.
    pub fn set_measure_timing(&mut self, on: bool) {
        self.measure_timing = on;
    }

    /// Watches the shaders and reloads them live, as the desktop viewer does, or (the RPC session) waits for its
    /// client's `reload`.
    pub fn set_auto_reload(&mut self, on: bool) {
        self.watcher.set_attached(on);
    }

    /// Whether the timeline is playing (and owns the shot).
    pub fn timeline_playing(&self) -> bool {
        self.model.timeline_playing()
    }

    /// Paused on a 2D scene of the timeline: the viewport keeps showing its
    /// page (a diagram or a sources card), not the 3D state behind it.
    pub fn paused_page(&self) -> bool {
        self.model.paused_page(self.timeline.as_ref())
    }

    /// Paused on a 2D scene that shows a diagram: the viewport is the diagram's panel, zoomed and panned.
    pub fn paused_diagram(&self) -> bool {
        self.model.paused_diagram(self.timeline.as_ref())
    }

    /// The state that is rendered: the playing timeline's frame, or the
    /// interactive state (a paused timeline's shot, or a demonstration with
    /// its animation applied while it plays).
    pub fn render_state(&self) -> ShotState {
        self.model.render_state(self.timeline.as_ref())
    }

    pub fn default_state(&mut self, demo: impl Into<DemoId>) -> ShotState {
        let demo = demo.into();
        self.renderer
            .as_mut()
            .map(|r| r.default_state(demo))
            .unwrap_or_else(|| ShotState::for_demo(demo))
    }
}
