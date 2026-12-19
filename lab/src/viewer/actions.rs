//! The viewer's changes sent through `update` (src/viewer/model/update.rs), the features' follow-ups run with
//! the viewer as their host, and the features' host itself.

use super::*;

impl App {
    /// Send `msg` through `update`, then run what it left for the features (with the viewer as their host), in
    /// order; the outcome lists the follow-ups, already run. A refusal leaves the model as it was.
    pub(crate) fn send(&mut self, msg: Msg) -> Result<msg::Outcome, Refusal> {
        follow_ups::send(self, msg)
    }

    /// Do `action`, as the user asked it; one that would discard what a feature holds unsaved (leaving, the values
    /// reset) waits for the user's answer instead (`Change::Confirm`). What it refuses is dropped.
    pub fn apply(&mut self, action: Change) {
        let _ = self.send(Msg::user(action));
    }

    /// Do `action` as a script's (a `ViewerTest`'s, a snapshot page's): what it refuses is dropped.
    pub fn apply_scripted(&mut self, action: Change) {
        let _ = self.send(Msg::new(Source::Script, action));
    }

    /// Open `demo` at its defaults, paused, as its key does (`source` asking).
    pub(crate) fn select_demo(&mut self, source: Source, demo: impl Into<DemoId>) {
        let _ = self.send(Msg::new(source, Change::SelectDemo(demo.into())));
    }

    pub fn stop_audio(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.stop();
        }
    }

    /// Tell the feature of `tab` (src/feature/) it was selected.
    pub(super) fn select_feature(&mut self, tab: DockTab) {
        follow_ups::select_feature(self, tab);
    }

    /// Update every feature: what its UI asked, done with the viewer.
    pub(super) fn update_features(&mut self) {
        self.with_features(|features, host| {
            features.states_mut().for_each(|state| state.update(host))
        });
    }

    /// Run `f` on the features with the viewer as their host, then apply what they asked of it.
    pub(super) fn with_features(
        &mut self,
        f: impl FnOnce(&mut crate::feature::Features, &mut dyn crate::feature::Host),
    ) {
        follow_ups::with_features(self, f);
    }

    /// Set a value by key on the main view, as `values.set` does (`set_live_value`), whatever view is focused.
    pub(crate) fn set_value(&mut self, source: Source, name: &str, value: f32) {
        let key = name.to_string();
        let _ = self.send(Msg::new(source, Change::SetLiveValue { key, value }));
    }

    /// The cameras the frame shows: the main one and the free one.
    pub fn cameras(&self) -> (crate::camera::OrbitCamera, crate::camera::FreeCamera) {
        let state = self.render_state();
        (state.camera, state.free_camera)
    }

    /// Places the main camera as the dock's camera sliders do: the intro and any play stop.
    pub(crate) fn place_camera(&mut self, source: Source, camera: crate::camera::OrbitCamera) {
        let _ = self.send(Msg::new(source, Change::PlaceMainCamera(camera)));
    }

    /// Places the free camera, its `on` showing the scene from it (or hiding it again).
    pub(crate) fn place_free_camera(&mut self, source: Source, free: crate::camera::FreeCamera) {
        let _ = self.send(Msg::new(source, Change::PlaceFreeCamera(free)));
    }
}

impl App {
    /// Do what a change asked beyond the model: the narration's player, and the clock's anchor and notices.
    fn run_effect(&mut self, effect: &Effect) {
        match *effect {
            Effect::RestartAudio { frame, speed } => {
                let fps = self.timeline_fps();
                let started = self.audio.as_mut().is_some_and(|a| {
                    a.set_speed(speed);
                    a.play_from(frame as f64 / fps)
                });
                self.clock.anchor_audio(started, frame, Instant::now());
            }
            Effect::StopAudio => self.stop_audio(),
            Effect::SetGain(gain) => {
                if let Some(a) = self.audio.as_mut() {
                    a.set_gain(gain);
                }
            }
            Effect::Skipped(seconds) => self.clock.skipped(seconds, Instant::now()),
            Effect::SaveLayout(layout) => self.save_layout(layout),
            Effect::Exit(how) => {
                self.exit = how;
                self.leaving = true;
            }
        }
    }

    /// Write `layout` to the settings file, the other settings as it has them; a popup says so if it fails.
    fn save_layout(&mut self, layout: crate::config::ViewerLayout) {
        let Some(path) = self.options.settings.clone() else {
            return;
        };
        if let Err(e) = crate::config::Config::save_layout(&path, layout) {
            self.popups.push(
                Popup::new(crate::i18n::tr("ui-layout_not_saved"), format!("{e:#}"))
                    .closing_after(8.0),
            );
        }
    }
}

impl follow_ups::Viewer for App {
    fn update_model(&mut self, msg: Msg) -> Result<msg::Outcome, Refusal> {
        let timeline_now = self.anchored_frame(Instant::now());
        let App {
            model,
            timeline,
            renderer,
            inspecting,
            features,
            input,
            ..
        } = self;
        let content = model::Content {
            timeline: timeline.as_ref(),
            drawn: renderer.as_ref().map(|r| r.frame_layout()),
            overs: renderer
                .as_ref()
                .map_or_else(Vec::new, |r| r.last_overs.clone()),
            inspecting: inspecting.as_deref(),
            timeline_now,
            features,
        };
        let scenes: &mut dyn model::Scenes = match renderer.as_mut() {
            Some(r) => r,
            None => &mut model::NoScenes,
        };
        let selects = matches!(msg.change, Change::Select(_));
        let source = msg.source.clone();
        let outcome = model::update(model, &content, scenes, msg)?;
        if selects {
            input.selected();
        }
        self.moved.note(&source, outcome.changed);
        for effect in &outcome.effects {
            self.run_effect(effect);
        }
        Ok(outcome)
    }

    fn features_mut(&mut self) -> &mut crate::feature::Features {
        &mut self.features
    }

    fn take_feature_actions(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.feature_actions)
    }

    fn opened(&self) -> Option<DockTab> {
        self.options.tab
    }

    fn features_ran(&mut self, before: crate::camera::OrbitCamera) {
        let changed = msg::Changed {
            main_camera: self.model.shot().camera != before,
            ..Default::default()
        };
        self.moved.note(&Source::Feature(""), changed);
    }
}

impl crate::feature::Host for App {
    fn state(&self) -> &ShotState {
        self.model.shot()
    }

    fn state_mut(&mut self) -> &mut ShotState {
        self.model.shot_mut_for_features()
    }

    fn interactive(&self) -> bool {
        !self.timeline_playing()
    }

    fn ready(&self) -> bool {
        self.renderer.is_some() && !self.model.timeline_mode()
    }

    fn default_state(&mut self, demo: DemoId) -> ShotState {
        App::default_state(self, demo)
    }

    fn set_state(&mut self, state: ShotState) {
        let _ = self.send(Msg::new(
            Source::Feature(""),
            Change::SetShot(Box::new(state)),
        ));
    }

    fn show(&mut self, state: ShotState) {
        let _ = self.send(Msg::new(
            Source::Feature(""),
            Change::ShowShot(Box::new(state)),
        ));
    }

    fn set_value(&mut self, key: &'static str, value: f32) {
        let key = key.to_string();
        let _ = self.send(Msg::new(
            Source::Feature(""),
            Change::SetLiveValue { key, value },
        ));
    }

    fn renderer(&mut self) -> Option<&mut Renderer> {
        self.renderer.as_mut()
    }

    fn act(&mut self, action: Change) {
        self.feature_actions.push(action);
    }

    fn pointer(&mut self, at: [f32; 2], press: Option<bool>) {
        self.cursor_moved(Vec2::from(at));
        if let Some(pressed) = press {
            self.mouse_button(MouseButton::Left, pressed);
        }
    }

    fn tab(&self) -> DockTab {
        self.model.tab()
    }

    fn timeline_chapter(&self) -> Option<u32> {
        self.timeline
            .as_ref()
            .filter(|_| self.model.timeline_mode())
            .map(|t| t.chapter_at(self.model.timeline_frame()).number)
    }

    /// Paused: the caption at or last before the frame, and the one before that.
    fn captions(&self) -> (Option<String>, Option<String>) {
        let Some(t) = self
            .timeline
            .as_ref()
            .filter(|_| self.model.timeline_mode() && !self.model.playing())
        else {
            return (None, None);
        };
        let (_, beat) = t.beat_at(self.model.timeline_frame());
        let at = beat
            .captions
            .iter()
            .rposition(|c| c.start <= self.model.timeline_frame());
        (
            at.and_then(|i| i.checked_sub(1))
                .map(|i| beat.captions[i].text.clone()),
            at.map(|i| beat.captions[i].text.clone()),
        )
    }
}
