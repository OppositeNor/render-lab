//! `update`: the one function that writes the viewer's model. A message's change is checked, then applied; what it
//! needs of the viewer besides the model comes through `Content` (what it reads) and `Scenes` (a demonstration's
//! defaults).

use super::Model;
use crate::animation::Intro;
use crate::renderer::Renderer;
use crate::shot::{DemoId, ShotState, Timeline};
use crate::view::ViewId;
use crate::viewer::ViewerExit;
use crate::viewer::effect::Effect;
use crate::viewer::msg::{CameraTarget, Change, Changed, Msg, Outcome, Refusal};

mod layout;
mod playback;

/// What `update` reads besides the model, and never writes: the loaded timeline, what the window last drew (its
/// layout, the views over the main one), the features' answers, the clock's reading.
pub(crate) struct Content<'a> {
    pub timeline: Option<&'a Timeline>,
    /// The window's layout as last drawn (none before a frame is): where a window a drag moves is.
    pub drawn: Option<crate::ui::Layout>,
    /// The views stacked over the main one (src/view.rs), each with its name and camera as last drawn.
    pub overs: Vec<(ViewId, &'static str, crate::camera::OrbitCamera)>,
    /// The frame the playing timeline's clock reads now (from its anchor, which the viewer keeps).
    pub timeline_now: u64,
    pub opened: Option<crate::ui::DockTab>,
    pub ready: bool,
    pub features: &'a crate::feature::Features,
}

/// What gives a demonstration's defaults: the renderer, which prepares the demonstration's scene for them (its
/// values from the scene's data), or, without one, the demonstration's own (`NoScenes`).
pub(crate) trait Scenes {
    fn default_state(&mut self, demo: DemoId) -> ShotState;
}

impl Scenes for Renderer {
    fn default_state(&mut self, demo: DemoId) -> ShotState {
        Renderer::default_state(self, demo)
    }
}

/// No scene loaded (no GPU, or still loading): a demonstration's defaults are its own.
pub(crate) struct NoScenes;

impl Scenes for NoScenes {
    fn default_state(&mut self, demo: DemoId) -> ShotState {
        ShotState::for_demo(demo)
    }
}

/// Apply `msg`'s change to `model`, or refuse it (and leave the model as it was).
pub(crate) fn update(
    model: &mut Model,
    cx: &Content<'_>,
    scenes: &mut dyn Scenes,
    msg: Msg,
) -> Result<Outcome, Refusal> {
    check(model, cx, &msg.change)?;
    let (camera, played) = (model.state.camera, model.timeline_playing());
    let mut up = Updater {
        free_left: model.free_view,
        m: model,
        cx,
        scenes,
        effects: Vec::new(),
    };
    up.apply(msg.change);
    let changed = Changed {
        main_camera: up.m.state.camera != camera,
        free_camera: up.m.free_view != up.free_left,
        playback_started: !played && up.m.timeline_playing(),
    };
    Ok(Outcome {
        effects: up.effects,
        changed,
    })
}

/// Whether `update` would refuse `change`, and why: the same rules, without applying it. The timeline playing
/// refuses an edit it owns (`apply_edit`'s guards); nothing to toggle or play without a timeline.
pub(super) fn check(model: &Model, cx: &Content<'_>, change: &Change) -> Result<(), Refusal> {
    // None for a change a feature's unsaved work holds for the user's answer: it is held, not applied.
    if matches!(change, Change::Confirm(_)) || holds(model, change).is_some() {
        return Ok(());
    }
    let edit = match change {
        Change::ToggleTimeline if cx.timeline.is_none() => return Err(Refusal::Ignored),
        Change::PlayTimeline { .. } | Change::PauseTimeline => {
            return refuse_without_timeline(model);
        }
        Change::SetParam(..) | Change::ResetParameters => Edit::Values,
        Change::SetHighlight(_) => Edit::Highlight,
        Change::SetPanel(_) | Change::Inspect(_) => Edit::PanelOrInspect,
        // The dock's camera sliders: a playing timeline holds the main camera, not the free one's view or a
        // view's own camera (`apply_edit`'s guards).
        Change::SetCamera(_)
            if !(model.focus == ViewId::FREE && free_camera_on(model, cx))
                && over_camera(cx, model.focus).is_none() =>
        {
            Edit::MainCamera
        }
        // The pointer's moves (a drag, the wheel, the fly keys): a playing timeline holds every camera but the
        // free one, a view's own too (`SetCamera` lets a view's own move).
        Change::MoveCamera { target, .. } if *target != CameraTarget::Free => Edit::MainCamera,
        Change::SetValues(_) => Edit::Values,
        Change::SetCameras { main: Some(_), .. } => Edit::MainCamera,
        _ => return Ok(()),
    };
    refuse_while_playing(model, edit)
}

/// What a playing timeline holds: an edit of its shot that would not show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    /// The shot's values (the dock's sliders, `values.set`, a reset).
    Values,
    /// The main camera (its sliders, a pointer's move, `camera.set`'s `main`).
    MainCamera,
    /// The panel's mode and the inspector's key.
    PanelOrInspect,
    /// The highlighted fields of the code.
    Highlight,
}

impl Edit {
    /// The edit as a refusal names it.
    pub(crate) fn what(self) -> &'static str {
        match self {
            Edit::Values => "the values",
            Edit::MainCamera => "the main camera",
            Edit::PanelOrInspect => "the panel and the inspector",
            Edit::Highlight => "the highlight",
        }
    }
}

/// The playback rule, written once: a playing timeline draws its own shot, so `edit` of it is refused. `update`
/// applies it, and the RPC's handlers ask it where their errors' order needs it.
pub(crate) fn refuse_while_playing(model: &Model, edit: Edit) -> Result<(), Refusal> {
    if model.timeline_playing() {
        return Err(Refusal::Playing { what: edit.what() });
    }
    Ok(())
}

/// The timeline rule, written once: playing or pausing needs a loaded timeline.
fn refuse_without_timeline(model: &Model) -> Result<(), Refusal> {
    if model.timeline.is_none() {
        return Err(Refusal::NoTimeline);
    }
    Ok(())
}

/// The message a feature's unsaved work holds `change` with (leaving, the values reset), if it does.
fn holds(model: &Model, change: &Change) -> Option<String> {
    if !matches!(change, Change::Home | Change::ResetParameters) {
        return None;
    }
    model
        .features
        .unsaved((!model.timeline_playing()).then_some(model.shot()))
}

/// Whether the viewport shows the free camera's view: the user's free camera, which the rendered state takes,
/// else the rendered state's.
fn free_camera_on(model: &Model, cx: &Content<'_>) -> bool {
    model.free_view.map_or_else(
        || model.render_state(cx.timeline).free_camera.on,
        |free| free.on,
    )
}

/// A view stacked over the main one (src/view.rs): its name and its camera as last drawn.
fn over_camera(
    cx: &Content<'_>,
    view: ViewId,
) -> Option<(&'static str, crate::camera::OrbitCamera)> {
    cx.overs
        .iter()
        .find(|(id, _, _)| *id == view)
        .map(|(_, name, camera)| (*name, *camera))
}

/// One `update`: the model, the viewer's other parts, and the effects and follow-ups collected so far.
struct Updater<'u, 'a> {
    m: &'u mut Model,
    cx: &'u Content<'a>,
    scenes: &'u mut dyn Scenes,
    effects: Vec<Effect>,
    /// The free camera the user placed as the change found it, or as a change of timeline mode left it (giving
    /// it back to the shot is not a move of it): what `Changed::free_camera` compares with.
    free_left: Option<crate::camera::FreeCamera>,
}

impl Updater<'_, '_> {
    fn select_feature(&mut self) {
        self.run_feature(self.m.tab.0, |model, cx| model.selected(cx));
    }

    /// Finish a feature's actions before resuming its caller. Each action observes
    /// the preceding one's tab, shot and playback state.
    fn run_feature(
        &mut self,
        id: &str,
        f: impl FnOnce(&mut dyn crate::feature::FeatureModel, &mut crate::feature::FeatureUpdate<'_>),
    ) {
        let mut cx = crate::feature::FeatureUpdate {
            shot: &self.m.state,
            tab: self.m.tab,
            interactive: !self.m.timeline_playing(),
            ready: self.cx.ready && !self.m.timeline_mode,
            scenes: self.scenes,
            actions: Vec::new(),
        };
        let Some(model) = self.m.features.edit(id) else {
            return;
        };
        f(model, &mut cx);
        for action in cx.actions {
            if check(self.m, self.cx, &action).is_ok() {
                self.apply(action);
            }
        }
    }

    /// The changes the clock, a script, an agent, a feature, or the pointer sends; the edits go on to `apply_edit`.
    fn apply_message(&mut self, change: Change, interactive: bool) {
        match change {
            Change::FeatureReady => self.select_feature(),
            Change::Feature { id, msg } => self.run_feature(id, |model, cx| model.update(&msg, cx)),
            Change::Skip(seconds) => self.skip(seconds),
            Change::Advance { to, dt } => self.advance(to, dt),
            Change::EndIntro => self.end_intro(),
            Change::IntroStep { t } => self.intro_step(t),
            Change::CancelIntro => self.m.intro = None,
            Change::SetFocus(view) => self.m.focus = view,
            Change::PlayTimeline { from } => self.play_timeline(from),
            Change::PauseTimeline => self.pause_timeline(),
            Change::MoveCamera { target, camera } => self.move_camera(target, camera),
            Change::SetClickedShot(state) => self.m.state = *state,
            Change::ReplaceShot(state) => self.m.state = *state,
            Change::SetDemo(demo) => self.m.state.demo = demo,
            Change::SetTimelineCursor {
                frame,
                mode,
                playing,
            } => {
                self.m.timeline_frame = frame;
                self.m.timeline_mode = mode;
                self.m.playing = playing;
            }
            Change::SetDiagramPreset(preset) => self.m.diagram_preset = preset,
            Change::Inspect(key) => crate::feature::graph::inspect(&mut self.m.state, key),
            Change::SetLiveValue { key, value } => self.set_live_value(&key, value),
            Change::SetChangedValues(values) => {
                for (key, value) in values {
                    // A value set before (its links, an animation stopped and baked) may have changed this one.
                    if self
                        .m
                        .state
                        .try_get(&key)
                        .is_none_or(|old| old.f32() != value)
                    {
                        self.set_live_value(&key, value);
                    }
                }
            }
            Change::PlaceMainCamera(camera) => self.set_cameras(Some(camera), None),
            Change::PlaceFreeCamera(free) => self.set_cameras(None, Some(free)),
            Change::SetCameras { main, free } => self.set_cameras(main, free),
            Change::SetValues(values) => {
                for (key, value) in values {
                    self.set_live_value(&key, value);
                }
            }
            Change::SetShot(state) => self.set_shot(*state),
            Change::ResetShot(state) => {
                self.m.state = *state;
                self.m.demo_time = 0.0;
                self.m.drift_from = 0.0;
            }
            Change::SetShotParts {
                values,
                camera,
                free_camera,
            } => {
                self.m.state.values = values;
                self.m.state.camera = camera;
                self.m.state.free_camera = free_camera;
            }
            Change::ShowShot(state) => {
                self.set_shot(*state);
                self.m.demo_time = 0.0;
                self.m.drift_from = 0.0;
                self.show_tab();
            }
            edit => self.apply_edit(edit, interactive),
        }
    }

    /// Do `action`; one that would discard what a feature holds unsaved (leaving, the values reset) waits for
    /// the user's answer instead (`Change::Confirm`).
    fn apply(&mut self, action: Change) {
        if let Change::Confirm(yes) = action {
            // The held action is done on yes, dropped on no.
            if let Some(confirm) = self.m.confirm.take()
                && yes
            {
                self.apply_now(confirm.action);
            }
            return;
        }
        if let Some(message) = holds(self.m, &action) {
            self.m.confirm = Some(crate::ui::Confirm { action, message });
            return;
        }
        self.apply_now(action);
    }

    fn apply_now(&mut self, action: Change) {
        let interactive = !self.m.timeline_playing();
        match action {
            Change::SelectDemo(d) => self.select_demo(d),
            Change::TogglePlay => {
                if self.m.playing {
                    self.stop();
                } else {
                    self.play();
                }
            }
            Change::Step => self.step(),
            Change::ToggleFreeCamera => {
                let shown = self.m.render_state(self.cx.timeline);
                let mut free = shown.free_camera;
                free.on = !free.on;
                // Turned on, it starts beside the main camera, seeing it and its view.
                if free.on {
                    free.place(&crate::camera::FreeCamera::beside(&shown.camera));
                }
                self.m.free_view = Some(free);
            }
            Change::Reset => self.reset(),
            Change::ToggleTimeline => self.toggle_timeline(),
            Change::Seek(fraction) => {
                let total = self.cx.timeline.map_or(0, |t| t.total_frames);
                self.seek((fraction.clamp(0.0, 1.0) as f64 * total as f64) as u64);
            }
            Change::SelectTab(tab) => {
                self.m.tab = tab;
                self.show_tab();
                self.select_feature();
            }
            Change::Home => {
                self.stop_audio();
                self.effects.push(Effect::Exit(ViewerExit::Back));
            }
            Change::Window(id, change) => self.change_window(id, change),
            Change::ToggleHelp => self.m.help = !self.m.help,
            Change::Select(id) => self.m.selected = id,
            Change::SetGizmo(mode) => self.m.gizmo_mode = mode,
            Change::SaveLayout | Change::ResetLayout | Change::LayoutPreset(_) => {
                self.layout_action(action)
            }
            Change::SetNarration(volume, finished) => {
                self.m.narration = volume;
                self.effects.push(Effect::SetGain(volume.gain()));
                // FFplay takes a volume when it starts: a playing narration restarts where it is.
                if finished && self.m.timeline_playing() {
                    self.start_audio();
                }
            }
            Change::SetSpeed(speed) => self.set_speed(speed),
            other => self.apply_message(other, interactive),
        }
    }

    /// A step: on a timeline its next frame; else the demonstration's animation on by one frame.
    fn step(&mut self) {
        self.stop();
        if self.m.timeline_mode {
            self.seek(self.m.timeline_frame + 1);
        } else {
            // Without a timeline, a step moves the demonstration's animation on by one frame at 30 per second.
            self.m.drift_from = self.m.demo_time;
            self.m.demo_time += 1.0 / 30.0;
            self.bake_animation();
        }
    }

    /// Everything back to the start: a timeline's first frame, or the demonstration's defaults, paused.
    fn reset(&mut self) {
        self.m.free_view = None;
        if self.m.timeline_mode {
            self.seek(0);
        } else {
            // Without a timeline, the demonstration starts over from its defaults, paused.
            self.m.state = self.default_state(self.m.state.demo);
            self.m.demo_time = 0.0;
            self.m.drift_from = 0.0;
            self.m.playing = false;
        }
    }

    /// Into the timeline or out of it, paused, the free camera given back to the shot.
    fn toggle_timeline(&mut self) {
        if self.cx.timeline.is_some() {
            self.stop_audio();
            self.m.playing = false;
            self.m.timeline_mode = !self.m.timeline_mode;
            self.m.free_view = None;
            self.free_left = None;
            if self.m.timeline_mode {
                self.take_timeline_shot();
            }
            self.show_tab();
        }
    }

    /// The timeline's and the narration's speed.
    fn set_speed(&mut self, speed: f32) {
        // Playing, the timeline goes on from where it is at the new speed, the narration with it.
        if self.m.timeline_playing() {
            let total = self.cx.timeline.map_or(0, |t| t.total_frames);
            self.m.timeline_frame = self.cx.timeline_now.min(total.saturating_sub(1));
            self.m.speed = speed;
            self.start_audio();
        } else {
            self.m.speed = speed;
        }
    }

    /// The actions that edit the state: a value (of the main view, a view a feature adds, or a view over the main
    /// one), a camera (the main one's, the free one's, or a view's), the record, the highlight, the panel, and the
    /// demonstration's defaults; only while no timeline plays (`interactive`), but the free camera's and a view's.
    /// `check` has refused what a playing timeline holds.
    fn apply_edit(&mut self, action: Change, interactive: bool) {
        match action {
            // A view a feature adds focused (the experiment's reference): the slider sets that view's value.
            Change::SetParam(key, value)
                if interactive
                    && self.m.focus != ViewId::MAIN
                    && self
                        .m
                        .features
                        .view_state(self.m.focus, &self.m.state)
                        .is_some() =>
            {
                let view = self.m.focus;
                self.m.features.set_value(view, key, value);
            }
            // A view stacked over the main one focused: the slider sets that view's value (src/view.rs).
            Change::SetParam(name, value)
                if interactive && over_camera(self.cx, self.m.focus).is_some() =>
            {
                let (view, _) =
                    over_camera(self.cx, self.m.focus).expect("a view over the main one");
                self.m.state.set(&format!("view.{view}.{name}"), value);
                for (k, v) in crate::investigation::current().linked_params(name, value) {
                    self.m.state.set(&format!("view.{view}.{k}"), v);
                }
            }
            Change::SetParam(name, value) if interactive => self.set_live_value(name, value),
            // The free camera's view focused: the camera sliders move the free camera.
            Change::SetCamera(camera)
                if self.m.focus == ViewId::FREE && free_camera_on(self.m, self.cx) =>
            {
                self.free_view().place(&camera);
            }
            Change::SetCamera(camera) if over_camera(self.cx, self.m.focus).is_some() => {
                let (view, _) =
                    over_camera(self.cx, self.m.focus).expect("a view over the main one");
                self.m.state.set_own_camera(view, &camera);
            }
            Change::SetCamera(camera) if interactive => {
                // The camera sliders show the swayed view; hold it before changing it.
                self.end_intro();
                self.stop();
                self.m.state.camera = camera;
            }
            Change::SetHighlight(fields) if interactive => self.m.state.highlight = fields,
            Change::SetPanel(mode) if interactive => self.m.state.panel = mode,
            Change::ResetParameters if interactive => self.reset_parameters(),
            _ => {}
        }
    }

    /// The dock's values back to the demonstration's defaults, paused.
    fn reset_parameters(&mut self) {
        // The camera stays unless the dock shows it (the overview's camera sliders).
        self.stop();
        let demo = self.m.state.demo;
        let defaults = self.default_state(demo);
        let camera = if crate::investigation::current().resets_camera(demo) {
            defaults.camera
        } else {
            self.m.state.camera
        };
        self.m.state = ShotState { camera, ..defaults };
        self.m.demo_time = 0.0;
        self.m.drift_from = 0.0;
        self.m.playing = false;
    }

    /// Make `state` the live one: the animation stopped and the camera's intro cut.
    fn set_shot(&mut self, state: ShotState) {
        self.stop();
        self.m.intro = None;
        self.m.state = state;
    }

    /// Set a value of the live state, as its dock slider does: taking hold of an animated value stops the
    /// animation where it is; the values linked to it follow.
    fn set_live_value(&mut self, name: &str, value: f32) {
        if self.m.playing && self.animated(name) {
            self.stop();
        }
        let linked = crate::investigation::current().linked_params(name, value);
        self.m.state.set(name, value);
        for (k, v) in &linked {
            self.m.state.set(k, *v);
        }
        if let Some(free) = self.m.free_view.as_mut() {
            // The free camera the frame shows is the user's override: it takes the value, and those linked to it.
            for (k, v) in
                std::iter::once((name, value)).chain(linked.iter().map(|(k, v)| (&**k, *v)))
            {
                crate::values::Reflect::set(free, k, crate::values::Value::F32(v));
            }
        }
    }

    /// The main camera placed as the dock's sliders place it (the main view focused), then the free camera.
    fn set_cameras(
        &mut self,
        main: Option<crate::camera::OrbitCamera>,
        free: Option<crate::camera::FreeCamera>,
    ) {
        if let Some(camera) = main {
            self.m.focus = ViewId::MAIN;
            self.apply(Change::SetCamera(camera));
        }
        if let Some(free) = free {
            self.m.free_view = Some(free);
            self.m.state.free_camera = free;
        }
    }

    /// The pointer moved the camera of `target` to `camera`; the intro, still gliding, stops where it is first.
    fn move_camera(&mut self, target: CameraTarget, camera: crate::camera::OrbitCamera) {
        match target {
            CameraTarget::Free => self.free_view().place(&camera),
            CameraTarget::Over(name) => {
                self.end_intro();
                self.m.state.set_own_camera(name, &camera);
            }
            CameraTarget::Main => {
                self.end_intro();
                self.m.state.camera = camera;
            }
        }
    }

    /// The free camera the user moves: theirs, else the shown one, now theirs.
    fn free_view(&mut self) -> &mut crate::camera::FreeCamera {
        // The shown one is the rendered state's: evaluated only when the user has none yet.
        if self.m.free_view.is_none() {
            let shown = self.m.render_state(self.cx.timeline);
            self.m.free_view = Some(shown.free_camera);
        }
        self.m
            .free_view
            .as_mut()
            .expect("the free camera was just set")
    }

    /// `demo` at its defaults: the renderer's (its scene's values), else the demonstration's own.
    fn default_state(&mut self, demo: impl Into<DemoId>) -> ShotState {
        self.scenes.default_state(demo.into())
    }

    /// Stop the intro where it is, keeping its camera, so the user's camera input carries on from what they see.
    fn end_intro(&mut self) {
        if let Some(glide) = self.m.intro.take() {
            self.m.state.camera = glide.motion.camera(self.m.state.camera, glide.t);
        }
    }

    /// The intro `t` seconds in: over at its end (where its camera is the shot's own).
    fn intro_step(&mut self, t: f32) {
        if t >= Intro::SECONDS {
            self.m.intro = None;
        } else if let Some(glide) = self.m.intro.as_mut() {
            glide.t = t;
        }
    }
}
