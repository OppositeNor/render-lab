//! `update`: the one function that writes the viewer's model. A message's change is checked, then applied; what it
//! needs of the viewer besides the model comes through `UpdateCtx`.

use super::Model;
use crate::animation::IntroMove;
use crate::popup::Popups;
use crate::renderer::Renderer;
use crate::shot::{DemoId, ShotState, Timeline};
use crate::ui::ViewerAction;
use crate::view::ViewId;
use crate::viewer::msg::{After, CameraTarget, Change, Msg, Outcome, Refusal};
use crate::viewer::{ViewerExit, ViewerOptions};
use std::time::Instant;

mod layout;
mod playback;

pub(crate) use playback::anchored_frame;

/// The parts of the viewer besides the model that `update` reads or writes: the loaded timeline, the renderer (a
/// demonstration's defaults, the frame's layout), the narration, the clock, the intro, how the viewer is left.
///
/// A temporary bridge while the viewer becomes model, controllers, and views (#62): each later stage moves a part
/// out of it (the input's, the clock's), and effects replace the rest, until it is gone.
pub(crate) struct UpdateCtx<'a> {
    pub timeline: Option<&'a Timeline>,
    pub renderer: Option<&'a mut Renderer>,
    /// The inspector key a read draws in this render (the rendered state shows it).
    pub inspecting: Option<&'a str>,
    pub audio: Option<&'a mut crate::audio::AudioPlayer>,
    pub timeline_anchor: &'a mut (Instant, u64),
    pub skip: &'a mut Option<(i64, Instant)>,
    pub intro: &'a mut Option<(IntroMove, Instant)>,
    pub exit: &'a mut ViewerExit,
    pub leaving: &'a mut bool,
    pub popups: &'a mut Popups,
    pub options: &'a ViewerOptions,
    pub gizmo_hover: &'a mut Option<crate::gizmo::Handle>,
    pub features: &'a crate::feature::Features,
}

/// Apply `msg`'s change to `model`, or refuse it (and leave the model as it was). What the features must do after
/// it comes back in the outcome.
pub(crate) fn update(
    model: &mut Model,
    cx: &mut UpdateCtx<'_>,
    msg: Msg,
) -> Result<Outcome, Refusal> {
    check(model, cx, &msg.change)?;
    let mut up = Updater {
        m: model,
        cx,
        after: Vec::new(),
    };
    up.change(msg.change)?;
    Ok(Outcome { after: up.after })
}

/// Whether `update` would refuse `change`, and why: the same rules, without applying it.
pub(super) fn check(model: &Model, cx: &UpdateCtx<'_>, change: &Change) -> Result<(), Refusal> {
    match change {
        Change::Action(action) => check_action(model, cx, action),
        Change::PlayTimeline { .. } | Change::PauseTimeline if model.timeline.is_none() => {
            Err(Refusal::NoTimeline)
        }
        _ => Ok(()),
    }
}

/// An action's refusal: none for one a feature's unsaved work holds for the user's answer (it is held, not
/// applied); the timeline playing for an edit it owns (`apply_edit`'s guards); nothing to toggle without a timeline.
fn check_action(model: &Model, cx: &UpdateCtx<'_>, action: &ViewerAction) -> Result<(), Refusal> {
    if matches!(action, ViewerAction::Confirm(_)) || holds(cx, action).is_some() {
        return Ok(());
    }
    let playing = model.timeline_playing();
    let what = match action {
        ViewerAction::ToggleTimeline if cx.timeline.is_none() => return Err(Refusal::Ignored),
        ViewerAction::SetParam(..) | ViewerAction::ResetParameters => "the values",
        ViewerAction::SetHighlight(_) => "the highlight",
        ViewerAction::SetPanel(_) => "the panel and the inspector",
        // A playing timeline holds the main camera, not the free one's view or a view's own camera.
        ViewerAction::SetCamera(_)
            if !(model.focus == ViewId::FREE && free_camera_on(model, cx))
                && over_camera(cx, model.focus).is_none() =>
        {
            "the main camera"
        }
        _ => return Ok(()),
    };
    if playing {
        return Err(Refusal::Playing { what });
    }
    Ok(())
}

/// The message a feature's unsaved work holds `action` with (leaving, the values reset), if it does.
fn holds(cx: &UpdateCtx<'_>, action: &ViewerAction) -> Option<String> {
    if !matches!(action, ViewerAction::Home | ViewerAction::ResetParameters) {
        return None;
    }
    cx.features.states().find_map(|s| s.unsaved())
}

/// Whether the viewport shows the free camera's view: the user's free camera, which the rendered state takes,
/// else the rendered state's.
fn free_camera_on(model: &Model, cx: &UpdateCtx<'_>) -> bool {
    model.free_view.map_or_else(
        || {
            model
                .render_state(cx.timeline, cx.inspecting)
                .free_camera
                .on
        },
        |free| free.on,
    )
}

/// A view stacked over the main one (src/view.rs): its name and its camera as last drawn.
fn over_camera(
    cx: &UpdateCtx<'_>,
    view: ViewId,
) -> Option<(&'static str, crate::camera::OrbitCamera)> {
    cx.renderer
        .as_deref()?
        .last_overs
        .iter()
        .find(|(id, _, _)| *id == view)
        .map(|(_, name, camera)| (*name, *camera))
}

/// One `update`: the model, the viewer's other parts, and the follow-ups collected so far.
struct Updater<'u, 'a> {
    m: &'u mut Model,
    cx: &'u mut UpdateCtx<'a>,
    after: Vec<After>,
}

impl Updater<'_, '_> {
    fn change(&mut self, change: Change) -> Result<(), Refusal> {
        match change {
            Change::Action(action) => self.apply(action),
            Change::SettleDemo => self.settle_demo(),
            Change::Skip(seconds) => self.skip(seconds),
            Change::Advance { to, dt } => self.advance(to, dt),
            Change::EndIntro { camera } => self.m.state.camera = camera,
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
            Change::PlaceMainCamera(camera) => {
                self.m.focus = ViewId::MAIN;
                self.apply(ViewerAction::SetCamera(camera));
            }
            Change::PlaceFreeCamera(free) => {
                self.m.free_view = Some(free);
                self.m.state.free_camera = free;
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
        }
        Ok(())
    }

    /// Do `action`; one that would discard what a feature holds unsaved (leaving, the values reset) waits for
    /// the user's answer instead (`ViewerAction::Confirm`). Asked while a follow-up waits, it runs after that.
    fn apply(&mut self, action: ViewerAction) {
        if !self.after.is_empty() {
            self.after.push(After::Action(action));
            return;
        }
        if let ViewerAction::Confirm(yes) = action {
            // The held action is done on yes, dropped on no.
            if let Some(confirm) = self.m.confirm.take()
                && yes
            {
                self.apply_now(confirm.action);
            }
            return;
        }
        if let Some(message) = holds(self.cx, &action) {
            self.m.confirm = Some(crate::ui::Confirm { action, message });
            return;
        }
        self.apply_now(action);
    }

    fn apply_now(&mut self, action: ViewerAction) {
        if !self.after.is_empty() {
            self.after.push(After::Action(action));
            return;
        }
        let interactive = !self.m.timeline_playing();
        match action {
            ViewerAction::SelectDemo(d) => self.select_demo(d),
            ViewerAction::TogglePlay => {
                if self.m.playing {
                    self.stop();
                } else {
                    self.play();
                }
            }
            ViewerAction::Step => self.step(),
            ViewerAction::ToggleFreeCamera => {
                let shown = self.m.render_state(self.cx.timeline, self.cx.inspecting);
                let mut free = shown.free_camera;
                free.on = !free.on;
                // Turned on, it starts beside the main camera, seeing it and its view.
                if free.on {
                    free.place(&crate::camera::FreeCamera::beside(&shown.camera));
                }
                self.m.free_view = Some(free);
            }
            ViewerAction::Reset => self.reset(),
            ViewerAction::ToggleTimeline => self.toggle_timeline(),
            ViewerAction::Seek(fraction) => {
                let total = self.cx.timeline.map_or(0, |t| t.total_frames);
                self.seek((fraction.clamp(0.0, 1.0) as f64 * total as f64) as u64);
            }
            ViewerAction::SelectTab(tab) => {
                self.m.tab = tab;
                self.show_tab();
                self.after.push(After::SelectFeature);
            }
            ViewerAction::Home => {
                self.stop_audio();
                *self.cx.exit = ViewerExit::Back;
                *self.cx.leaving = true;
            }
            ViewerAction::Window(id, change) => self.change_window(id, change),
            ViewerAction::ToggleHelp => self.m.help = !self.m.help,
            ViewerAction::Select(id) => {
                self.m.selected = id;
                *self.cx.gizmo_hover = None;
            }
            ViewerAction::SetGizmo(mode) => self.m.gizmo_mode = mode,
            ViewerAction::SaveLayout
            | ViewerAction::ResetLayout
            | ViewerAction::LayoutPreset(_) => self.layout_action(action),
            ViewerAction::SetNarration(volume, finished) => {
                self.m.narration = volume;
                if let Some(a) = self.cx.audio.as_deref_mut() {
                    a.set_gain(volume.gain());
                }
                // FFplay takes a volume when it starts: a playing narration restarts where it is.
                if finished && self.m.timeline_playing() {
                    self.start_audio();
                }
            }
            ViewerAction::SetSpeed(speed) => self.set_speed(speed),
            action => self.apply_edit(action, interactive),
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
            self.m.free_view = crate::viewer::App::PLACED_AFTER_TOGGLE;
            self.m.timeline_toggles += 1;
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
            self.m.timeline_frame = self
                .anchored_frame(Instant::now())
                .min(total.saturating_sub(1));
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
    fn apply_edit(&mut self, action: ViewerAction, interactive: bool) {
        match action {
            // A view a feature adds focused (the experiment's reference): the slider sets that view's value.
            ViewerAction::SetParam(key, value)
                if interactive
                    && self.m.focus != ViewId::MAIN
                    && self
                        .cx
                        .features
                        .view_state(self.m.focus, &self.m.state)
                        .is_some() =>
            {
                let view = self.m.focus;
                self.after.push(After::FeatureValue { view, key, value });
            }
            // A view stacked over the main one focused: the slider sets that view's value (src/view.rs).
            ViewerAction::SetParam(name, value)
                if interactive && over_camera(self.cx, self.m.focus).is_some() =>
            {
                let (view, _) =
                    over_camera(self.cx, self.m.focus).expect("a view over the main one");
                self.m.state.set(&format!("view.{view}.{name}"), value);
                for (k, v) in crate::investigation::current().linked_params(name, value) {
                    self.m.state.set(&format!("view.{view}.{k}"), v);
                }
            }
            ViewerAction::SetParam(name, value) if interactive => self.set_live_value(name, value),
            // The free camera's view focused: the camera sliders move the free camera.
            ViewerAction::SetCamera(camera)
                if self.m.focus == ViewId::FREE && free_camera_on(self.m, self.cx) =>
            {
                self.free_view().place(&camera);
            }
            ViewerAction::SetCamera(camera) if over_camera(self.cx, self.m.focus).is_some() => {
                let (view, _) =
                    over_camera(self.cx, self.m.focus).expect("a view over the main one");
                self.m.state.set_own_camera(view, &camera);
            }
            ViewerAction::SetCamera(camera) if interactive => {
                // The camera sliders show the swayed view; hold it before changing it.
                self.end_intro();
                self.stop();
                self.m.state.camera = camera;
            }
            ViewerAction::SetHighlight(fields) if interactive => self.m.state.highlight = fields,
            ViewerAction::SetPanel(mode) if interactive => self.m.state.panel = mode,
            ViewerAction::ResetParameters if interactive => self.reset_parameters(),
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
        *self.cx.intro = None;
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
            let shown = self.m.render_state(self.cx.timeline, self.cx.inspecting);
            self.m.free_view = Some(shown.free_camera);
        }
        self.m
            .free_view
            .as_mut()
            .expect("the free camera was just set")
    }

    /// `demo` at its defaults: the renderer's (its scene's values), else the demonstration's own.
    fn default_state(&mut self, demo: impl Into<DemoId>) -> ShotState {
        let demo = demo.into();
        self.cx
            .renderer
            .as_deref_mut()
            .map(|r| r.default_state(demo))
            .unwrap_or_else(|| ShotState::for_demo(demo))
    }

    /// Stop the intro where it is, keeping its camera, so the user's camera input carries on from what they see.
    fn end_intro(&mut self) {
        if let Some((intro, started)) = self.cx.intro.take() {
            self.m.state.camera =
                intro.camera(self.m.state.camera, started.elapsed().as_secs_f32());
        }
    }
}
