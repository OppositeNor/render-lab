//! The viewer's model: the state a user or an agent changes (the shot, the timeline's cursor, the selection, the
//! layout, the tab), as plain data with no window, GPU, or egui in it. Only `update` (model/update.rs) writes it.

use crate::camera::FreeCamera;
use crate::config::ViewerLayout;
use crate::shot::{ShotState, Timeline};
use crate::ui::DockTab;
use crate::ui::windows::Preset;
use crate::view::ViewId;
use crate::volume::Volume;

mod update;
pub(crate) use update::{UpdateCtx, anchored_frame, update};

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
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Model {
    pub(crate) state: ShotState,
    /// The demonstration instance on screen: an animation started on another (or before the same demonstration was
    /// opened again) ends when the viewer changes.
    pub(crate) demo_instance: u64,
    /// The free camera as the user set it (toggled, or moved while on), over
    /// whatever the state or a playing timeline says, until Reset or a
    /// change of mode.
    pub(crate) free_view: Option<FreeCamera>,
    /// How many times timeline mode was entered or left (`ViewerAction::ToggleTimeline`, which gives the free
    /// camera back to the shot): a camera animation tells that reset from the user's move by it.
    pub(crate) timeline_toggles: u64,
    pub(crate) demo_time: f32,
    /// Demo time at which the camera sway of the playing animation started.
    pub(crate) drift_from: f32,
    pub(crate) playing: bool,
    /// The loaded timeline's clock, if there is one.
    pub(crate) timeline: Option<TimelineFacts>,
    pub(crate) timeline_frame: u64,
    pub(crate) timeline_mode: bool,
    /// The narration's volume; the viewer hands it back when it closes.
    pub(crate) narration: Volume,
    /// The timeline's speed, the narration's too (`ui::SPEEDS`; 1 by default).
    pub(crate) speed: f32,
    /// Paused on a diagram beat: a first view of it (a snapshot's: src/diagram.rs
    /// `Paused`), its zoom and centre, which the UI's view (zoom, pan, boxes moved) starts from.
    pub(crate) diagram_preset: Option<(f32, [f32; 2])>,
    /// The entity selected in the Scene window (src/entity.rs `Entity::id`), and what its gizmo does.
    pub(crate) selected: Option<String>,
    pub(crate) gizmo_mode: crate::gizmo::Mode,
    /// An action waiting for the user's answer: it would discard what a feature holds unsaved.
    pub(crate) confirm: Option<crate::ui::Confirm>,
    /// The help card is open.
    pub(crate) help: bool,
    /// The task layout shown (src/ui/windows.rs `Preset`), and the user's own layout it stands in for.
    pub(crate) preset: Option<Preset>,
    pub(crate) custom: Option<ViewerLayout>,
    pub(crate) tab: DockTab,
    /// The view the dock and the keyboard act on (src/view.rs): a click on a view focuses it.
    pub(crate) focus: ViewId,
    /// The layout's dragged sizes; the viewer hands them back when it closes.
    pub(crate) layout: ViewerLayout,
}

impl Model {
    pub fn new(opening: Opening, demo_instance: u64) -> Model {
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
        }
    }

    /// Whether the timeline is playing (and owns the shot).
    pub fn timeline_playing(&self) -> bool {
        self.timeline_mode && self.playing && self.timeline.is_some()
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
