//! The viewer's model: the state a user or an agent changes (the shot, the timeline's cursor, the selection, the
//! layout, the tab), as plain data with no window, GPU, or egui in it. Only `update` (model/update.rs) writes it.

use crate::animation::IntroMove;
use crate::camera::FreeCamera;
use crate::config::ViewerLayout;
use crate::shot::{ShotState, Timeline};
use crate::ui::DockTab;
use crate::ui::windows::Preset;
use crate::view::ViewId;
use crate::volume::Volume;

#[cfg(test)]
mod tests;
mod update;
pub(crate) use update::{Edit, UpdateCtx, refuse_while_playing, update};

/// What the model knows of the loaded timeline: that there is one, and its clock. The timeline itself is content
/// the viewer holds beside the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TimelineFacts {
    pub fps: u32,
    pub total_frames: u64,
}

impl TimelineFacts {
    pub fn of(timeline: &Timeline) -> TimelineFacts {
        TimelineFacts {
            fps: timeline.fps,
            total_frames: timeline.total_frames,
        }
    }
}

/// How the viewer opens: what `Model::new` starts from.
pub(crate) struct Opening {
    pub shot: ShotState,
    pub timeline: Option<TimelineFacts>,
    pub timeline_frame: u64,
    pub timeline_mode: bool,
    pub narration: Volume,
    pub tab: DockTab,
    pub layout: ViewerLayout,
    /// The camera's move into the first shot (src/animation.rs), if it makes one.
    pub intro: Option<IntroMove>,
}

/// The camera's move into the first shot, and how far into it the clock is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntroGlide {
    pub motion: IntroMove,
    /// Seconds since it started (the clock's, src/viewer/control/clock.rs).
    pub t: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    state: ShotState,
    /// The demonstration instance on screen: an animation started on another (or before the same demonstration was
    /// opened again) ends when the viewer changes.
    demo_instance: u64,
    /// The free camera as the user set it (toggled, or moved while on), over
    /// whatever the state or a playing timeline says, until Reset or a
    /// change of mode.
    free_view: Option<FreeCamera>,
    /// How many times timeline mode was entered or left (`Change::ToggleTimeline`, which gives the free
    /// camera back to the shot): a camera animation tells that reset from the user's move by it.
    timeline_toggles: u64,
    demo_time: f32,
    /// Demo time at which the camera sway of the playing animation started.
    drift_from: f32,
    playing: bool,
    /// The loaded timeline's clock, if there is one.
    timeline: Option<TimelineFacts>,
    timeline_frame: u64,
    timeline_mode: bool,
    /// The narration's volume; the viewer hands it back when it closes.
    narration: Volume,
    /// The timeline's speed, the narration's too (`ui::SPEEDS`; 1 by default).
    speed: f32,
    /// Paused on a diagram beat: a first view of it (a snapshot's: src/diagram.rs
    /// `Paused`), its zoom and centre, which the UI's view (zoom, pan, boxes moved) starts from.
    diagram_preset: Option<(f32, [f32; 2])>,
    /// The entity selected in the Scene window (src/entity.rs `Entity::id`), and what its gizmo does.
    selected: Option<String>,
    gizmo_mode: crate::gizmo::Mode,
    /// An action waiting for the user's answer: it would discard what a feature holds unsaved.
    confirm: Option<crate::ui::Confirm>,
    /// The help card is open.
    help: bool,
    /// The task layout shown (src/ui/windows.rs `Preset`), and the user's own layout it stands in for.
    preset: Option<Preset>,
    custom: Option<ViewerLayout>,
    tab: DockTab,
    /// The view the dock and the keyboard act on (src/view.rs): a click on a view focuses it.
    focus: ViewId,
    /// The layout's dragged sizes; the viewer hands them back when it closes.
    layout: ViewerLayout,
    /// The camera still gliding into the first shot.
    intro: Option<IntroGlide>,
}

impl Model {
    pub(crate) fn new(opening: Opening, demo_instance: u64) -> Model {
        Model {
            state: opening.shot,
            demo_instance,
            free_view: None,
            timeline_toggles: 0,
            demo_time: 0.0,
            drift_from: 0.0,
            playing: false,
            timeline: opening.timeline,
            timeline_frame: opening.timeline_frame,
            timeline_mode: opening.timeline_mode,
            narration: opening.narration,
            speed: 1.0,
            diagram_preset: None,
            selected: None,
            gizmo_mode: crate::gizmo::Mode::Move,
            confirm: None,
            help: false,
            preset: None,
            custom: None,
            tab: opening.tab,
            focus: ViewId::MAIN,
            layout: opening.layout,
            intro: opening.intro.map(|motion| IntroGlide { motion, t: 0.0 }),
        }
    }

    /// The interactive state (a paused timeline's shot, or the demonstration's).
    pub fn shot(&self) -> &ShotState {
        &self.state
    }

    /// The live state, for `feature::Host::state_mut` alone: the features still write the shot directly until
    /// they have models of their own (#62); nothing else may call it.
    pub(in crate::viewer) fn shot_mut_for_features(&mut self) -> &mut ShotState {
        &mut self.state
    }

    pub fn demo_instance(&self) -> u64 {
        self.demo_instance
    }

    /// The free camera the user (or an agent) placed, if any.
    pub fn free_view(&self) -> Option<FreeCamera> {
        self.free_view
    }

    pub fn timeline_toggles(&self) -> u64 {
        self.timeline_toggles
    }

    pub fn demo_time(&self) -> f32 {
        self.demo_time
    }

    pub fn playing(&self) -> bool {
        self.playing
    }

    pub fn timeline_frame(&self) -> u64 {
        self.timeline_frame
    }

    pub fn timeline_mode(&self) -> bool {
        self.timeline_mode
    }

    pub fn narration(&self) -> Volume {
        self.narration
    }

    pub fn speed(&self) -> f32 {
        self.speed
    }

    pub fn diagram_preset(&self) -> Option<(f32, [f32; 2])> {
        self.diagram_preset
    }

    pub fn selected(&self) -> Option<&String> {
        self.selected.as_ref()
    }

    pub fn gizmo_mode(&self) -> crate::gizmo::Mode {
        self.gizmo_mode
    }

    pub fn confirm(&self) -> Option<&crate::ui::Confirm> {
        self.confirm.as_ref()
    }

    pub fn help(&self) -> bool {
        self.help
    }

    pub fn preset(&self) -> Option<Preset> {
        self.preset
    }

    pub fn tab(&self) -> DockTab {
        self.tab
    }

    pub fn focus(&self) -> ViewId {
        self.focus
    }

    pub fn layout(&self) -> ViewerLayout {
        self.layout
    }

    /// The camera's glide into the first shot, while it lasts.
    pub fn intro(&self) -> Option<IntroGlide> {
        self.intro
    }

    /// The camera the intro shows now, on its way into the shot's, while it glides.
    pub fn intro_camera(&self) -> Option<crate::camera::OrbitCamera> {
        self.intro
            .map(|glide| glide.motion.camera(self.state.camera, glide.t))
    }

    /// `state` (a rendered state) with the intro's camera on its way into the shot.
    pub fn with_intro(&self, mut state: ShotState) -> ShotState {
        if let Some(glide) = self.intro {
            state.camera = glide.motion.camera(state.camera, glide.t);
        }
        state
    }

    /// Whether the timeline is playing (and owns the shot).
    pub fn timeline_playing(&self) -> bool {
        self.timeline_mode && self.playing && self.timeline.is_some()
    }

    /// Paused on a 2D scene of `timeline` (the loaded one): the viewport keeps showing its page (a diagram or a
    /// sources card), not the 3D state behind it.
    pub fn paused_page(&self, timeline: Option<&Timeline>) -> bool {
        match (timeline, self.timeline_mode && !self.playing) {
            (Some(t), true) => {
                t.beat_at(self.timeline_frame).1.kind == crate::shot::SceneType::TwoD
            }
            _ => false,
        }
    }

    /// Paused on a 2D scene of `timeline` that shows a diagram.
    pub fn paused_diagram(&self, timeline: Option<&Timeline>) -> bool {
        self.paused_page(timeline)
            && timeline.is_some_and(|t| t.beat_at(self.timeline_frame).1.shows_diagram())
    }

    /// The state that is rendered: the playing timeline's frame (of `timeline`, the loaded one), or the
    /// interactive state (a paused timeline's shot, or a demonstration with its animation applied while it
    /// plays); the inspector key a read draws (`inspecting`) shown in it.
    pub fn render_state(&self, timeline: Option<&Timeline>, inspecting: Option<&str>) -> ShotState {
        let mut s = match timeline {
            Some(t) if self.timeline_playing() => t.state_at(self.timeline_frame),
            _ => {
                let mut s = self.state.clone();
                if self.playing && !self.timeline_mode {
                    for (k, v) in crate::investigation::current().animation(s.demo, self.demo_time)
                    {
                        s.set(k, v);
                    }
                    crate::script::runtime::animate(s.demo, self.demo_time, &mut s);
                    s.camera = crate::shot::camera_drift(
                        s.camera,
                        self.drift_from,
                        self.demo_time,
                        super::drift(&s),
                    );
                }
                s
            }
        };
        if let Some(free) = self.free_view {
            s.free_camera = free;
        }
        // A read's inspection holds for its render, whatever it draws: a timeline's frame, or the shot a render
        // that ends the timeline leaves.
        if let Some(key) = inspecting {
            crate::feature::graph::inspect(&mut s, Some(key.to_string()));
        }
        s
    }
}
