//! The runtime sends each change through the model, then runs its effects.
use crate::viewer::*;

impl Scenes for Renderer {
    fn default_state(&mut self, demo: DemoId) -> ShotState {
        Renderer::default_state(self, demo)
    }
}

impl Viewer {
    pub(crate) fn send(&mut self, msg: Msg) -> Result<msg::Outcome, Refusal> {
        let timeline_now = self.anchored_frame(Instant::now());
        let Viewer {
            model,
            timeline,
            renderer,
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
            timeline_now,
            opened: self.options.tab,
            ready: renderer.is_some(),
            features,
        };
        let scenes: &mut dyn Scenes = match renderer.as_mut() {
            Some(r) => r,
            None => &mut effect::NoScenes,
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

    /// Do `action`, as the user asked it; one that would discard what a feature holds unsaved (leaving, the values
    /// reset) waits for the user's answer instead (`Change::Confirm`). What it refuses is dropped.
    #[cfg(test)]
    pub fn apply(&mut self, action: Change) {
        let _ = self.send(Msg::user(action));
    }

    /// Do `action` as a script's (a `ViewerTest`'s, a snapshot page's): what it refuses is dropped.
    pub fn apply_scripted(&mut self, action: Change) {
        let _ = script::send(self, action);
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

impl Viewer {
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
