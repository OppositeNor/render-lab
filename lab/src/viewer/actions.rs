//! The viewer's changes sent through `update` (src/viewer/model/update.rs), the features' follow-ups run with
//! the viewer as their host, and the features' host itself.

use super::*;

impl App {
    /// Send `msg` through `update`, then run what it left for the features (with the viewer as their host), in
    /// order; the outcome lists the follow-ups, already run. A refusal leaves the model as it was.
    pub(crate) fn send(&mut self, msg: Msg) -> Result<msg::Outcome, Refusal> {
        let App {
            model,
            timeline,
            renderer,
            inspecting,
            audio,
            timeline_anchor,
            skip,
            intro,
            exit,
            leaving,
            popups,
            options,
            gizmo_hover,
            features,
            ..
        } = self;
        let mut cx = model::UpdateCtx {
            timeline: timeline.as_ref(),
            renderer: renderer.as_mut(),
            inspecting: inspecting.as_deref(),
            audio: audio.as_mut(),
            timeline_anchor,
            skip,
            intro,
            exit,
            leaving,
            popups,
            options,
            gizmo_hover,
            features,
        };
        let source = msg.source.clone();
        let gesture = msg.gesture;
        let outcome = model::update(model, &mut cx, msg)?;
        for after in outcome.after.clone() {
            self.run_after(after, &source, gesture);
        }
        Ok(outcome)
    }

    /// One follow-up of a change `source` sent: a feature's hook with the viewer as its host, or an action asked
    /// while a follow-up waited.
    fn run_after(&mut self, after: After, source: &Source, gesture: Option<msg::GestureId>) {
        let again = |change| Msg {
            source: source.clone(),
            gesture,
            change,
        };
        match after {
            After::SelectFeature => self.select_feature(self.model.tab()),
            After::FeatureValue { view, key, value } => self.with_features(|features, _| {
                for state in features.states_mut() {
                    if state.set_value(view, key, value) {
                        break;
                    }
                }
            }),
            After::DemoSelected {
                old,
                old_defaults,
                defaults,
            } => {
                let change = crate::feature::DemoChange {
                    opened: self.options.tab,
                    old: &old,
                    old_defaults: &old_defaults,
                    defaults: &defaults,
                };
                // Every feature sees the change (the experiment may carry the changed values over).
                self.with_features(|features, host| {
                    for state in features.states_mut() {
                        state.demo_selected(&change, host);
                    }
                });
                let _ = self.send(again(Change::SettleDemo));
            }
            After::Action(action) => {
                let _ = self.send(again(Change::Action(action)));
            }
        }
    }

    /// Do `action`, as the user asked it; one that would discard what a feature holds unsaved (leaving, the values
    /// reset) waits for the user's answer instead (`ViewerAction::Confirm`). What it refuses is dropped.
    pub fn apply(&mut self, action: ViewerAction) {
        let _ = self.send(Msg::user(Change::Action(action)));
    }

    /// Tell the feature of `tab` (src/feature/) it was selected.
    pub(super) fn select_feature(&mut self, tab: DockTab) {
        self.with_features(|features, host| {
            if let Some(state) = features.state_mut(tab.0) {
                state.selected(host);
            }
        });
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
        let mut features = std::mem::take(&mut self.features);
        f(&mut features, self);
        self.features = features;
        for action in std::mem::take(&mut self.feature_actions) {
            self.apply(action);
        }
    }

    /// Set a value by key, as the dock's slider for it does: the same code path, so the RPC session's
    /// `values.set` and the dock cannot set a value differently.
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

    fn act(&mut self, action: ViewerAction) {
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
