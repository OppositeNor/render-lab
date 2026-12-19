//! What changes the viewer's model (model.rs): a message, from a source, through `update` (model/update.rs), the
//! one place the model is written.

use crate::view::ViewId;

/// A change of the model, and who asked for it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Msg {
    pub source: Source,
    /// The continuous gesture (a drag) the change belongs to; none for a one-off change.
    pub gesture: Option<GestureId>,
    pub change: Change,
}

impl Msg {
    pub fn new(source: Source, change: Change) -> Msg {
        Msg {
            source,
            gesture: None,
            change,
        }
    }

    /// A change the user made (the window's input, the dock, the panels).
    pub fn user(change: Change) -> Msg {
        Msg::new(Source::User, change)
    }
}

/// Who asked for a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    /// The user, through the window.
    User,
    /// An agent over remote control: its `hello` name; none for an unnamed stdio client.
    Agent(Option<String>),
    /// The viewer's clock (a playing timeline or demonstration moving on).
    Clock,
    /// An agent's animation (src/rpc/animate.rs), by its id.
    Animation(u64),
    /// A snapshot page or an autotest.
    Script,
    /// A feature (src/feature/), through `feature::Host`.
    Feature(&'static str),
}

/// One continuous gesture: every change of one drag carries the same id. The pointer's drags over the views
/// each take a new one; a widget's (a slider, a window's title bar or edge) carry its egui id while dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GestureId(pub u64);

/// What a message changes. Each variant does exactly what the code it replaces did.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    SelectDemo(crate::shot::DemoId),
    /// Play or pause; in a demonstration, play or stop its animation.
    TogglePlay,
    Step,
    /// Everything back to the demonstration's start, camera included.
    Reset,
    ToggleTimeline,
    SetParam(&'static str, f32),
    SetCamera(crate::camera::OrbitCamera),
    SetHighlight(Vec<String>),
    SetPanel(crate::shot::PanelMode),
    /// The dock's values back to the demonstration's defaults.
    ResetParameters,
    SelectTab(crate::ui::DockTab),
    /// Move the timeline to this share of its length.
    Seek(f32),
    /// Close the viewer and return to the homepage.
    Home,
    /// The narration's volume; `true` when the change is finished (src/volume.rs).
    SetNarration(crate::volume::Volume, bool),
    /// The timeline's and the narration's speed (one of `SPEEDS`).
    SetSpeed(f32),
    /// A window moved, docked, resized, collapsed, opened or closed (src/ui/windows.rs).
    Window(crate::ui::windows::WindowId, crate::ui::WindowChange),
    /// A window's drag ended: the layout is written to the settings.
    SaveLayout,
    /// The whole layout back to its defaults (and written).
    ResetLayout,
    /// Look through the free camera, or the main camera again (src/camera.rs `FreeCamera`).
    ToggleFreeCamera,
    /// Select an entity in the Scene window (src/entity.rs `Entity::id`), or nothing.
    Select(Option<String>),
    /// What the selected entity's gizmo does (src/gizmo.rs).
    SetGizmo(crate::gizmo::Mode),
    /// The question the viewer asked before an action that discards what a feature holds unsaved (`Confirm`)
    /// answered: true does the action, false drops it.
    Confirm(bool),
    /// Open or close the help card: what the viewer's context accepts (src/bindings.rs).
    ToggleHelp,
    /// A task's layout (src/ui/windows.rs `Preset`), or the user's own again (none).
    LayoutPreset(Option<crate::ui::windows::Preset>),
    /// The second half of `Change::SelectDemo`, once the features have seen the change of demonstration
    /// (`After::DemoSelected`): the clock back to the start, paused, out of the timeline, the tab's panel shown.
    SettleDemo,
    /// Skip a timeline this many seconds back or forward (Left and Right); presses in a row add up in the notice.
    Skip(i64),
    /// The clock moved on: a playing timeline to frame `to` (its end pauses it), or a playing demonstration's
    /// time by `dt` seconds.
    Advance {
        to: u64,
        dt: f32,
    },
    /// The intro cut where it is, the camera kept where it had got to.
    EndIntro,
    /// The clock moved the intro on: `t` seconds since it started (at its end, it is over).
    IntroStep {
        t: f32,
    },
    /// The intro dropped, the camera at the shot's (a snapshot or a session opening straight on it).
    CancelIntro,
    /// The view the dock and the keyboard act on.
    SetFocus(ViewId),
    /// Play the timeline (into timeline mode first), from `from` seconds if given.
    PlayTimeline {
        from: Option<f32>,
    },
    /// Pause the timeline where it is (nothing when it is paused already).
    PauseTimeline,
    /// The camera of a view moved by the pointer (a drag, the wheel, the fly keys), to `camera`. A playing
    /// timeline refuses it but for the free camera.
    MoveCamera {
        target: CameraTarget,
        camera: crate::camera::OrbitCamera,
    },
    /// The live state as a click handler left it (it ran on a copy).
    SetClickedShot(Box<crate::shot::ShotState>),
    /// The live state replaced, nothing else (a snapshot page's defaults).
    ReplaceShot(Box<crate::shot::ShotState>),
    /// The live state's demonstration, nothing else (a snapshot opening on one).
    SetDemo(crate::shot::DemoId),
    /// The timeline's cursor: its frame, timeline mode, and playing (a snapshot page's).
    SetTimelineCursor {
        frame: u64,
        mode: bool,
        playing: bool,
    },
    /// A paused diagram's first view: its zoom and centre (a snapshot page's).
    SetDiagramPreset(Option<(f32, [f32; 2])>),
    /// The frame graph's inspector on `key`'s resource, or off (src/feature/graph.rs `inspect`).
    Inspect(Option<String>),
    /// Set a value of the live state as its dock slider does, whatever view is focused: an animation that drives
    /// it stops; the values linked to it, and the free camera the user placed, follow.
    SetLiveValue {
        key: String,
        value: f32,
    },
    /// Place the main camera as the dock's camera sliders do: the main view focused, then `SetCamera` (which a
    /// playing timeline ignores; the focus moves anyway).
    PlaceMainCamera(crate::camera::OrbitCamera),
    /// Place the free camera, its `on` showing the scene from it (or hiding it again).
    PlaceFreeCamera(crate::camera::FreeCamera),
    /// Make `state` the live one: the animation stopped and the camera's intro cut (a feature's).
    SetShot(Box<crate::shot::ShotState>),
    /// `SetShot`, then the clock at the start and the tab's panel kept (a feature's).
    ShowShot(Box<crate::shot::ShotState>),
    /// Values set on the main view, each channel as resolved (`values.set`), in order; refused while the timeline
    /// plays.
    SetValues(Vec<(String, f32)>),
    /// The main camera placed (focusing the main view, as the dock's sliders) and the free camera placed, each if
    /// given (`camera.set`); the main one refused while the timeline plays.
    SetCameras {
        main: Option<crate::camera::OrbitCamera>,
        free: Option<crate::camera::FreeCamera>,
    },
    /// The live state replaced, the demonstration's clock at its start (a session opening a demonstration).
    ResetShot(Box<crate::shot::ShotState>),
    /// Values a gizmo's drag puts an entity at, in order: each set (`SetLiveValue`) only where the live shot,
    /// as the ones before left it, holds another.
    SetChangedValues(Vec<(String, f32)>),
    /// The live state's values and cameras replaced (a session's reload keeping them).
    SetShotParts {
        values: crate::values::ValueMap,
        camera: crate::camera::OrbitCamera,
        free_camera: crate::camera::FreeCamera,
    },
}

/// Whose camera the pointer moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraTarget {
    /// The free camera, on its view (the user's from then on).
    Free,
    /// The own camera of the view stacked over the main one by this name (src/view.rs).
    Over(&'static str),
    /// The main camera.
    Main,
}

/// Why `update` did not apply a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The timeline plays its own shot: the edit of `what` would not show (`SessionError::Playing`'s words).
    Playing { what: &'static str },
    /// There is no timeline to play or pause.
    NoTimeline,
    /// The change does nothing in this state; it has no meaning for an agent.
    Ignored,
}

/// What `update` did, besides the model: the I/O it asks for (run first, in order), and the features' hooks it
/// could not run itself (they need the viewer as their host), which `App::send` runs after it, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    pub effects: Vec<super::effect::Effect>,
    pub after: Vec<After>,
    pub changed: Changed,
}

/// What a change moved that an agent's animation holds (src/rpc/animate.rs): the main camera, the free camera the
/// user placed, and the timeline's playback, which takes the values and the main camera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Changed {
    pub main_camera: bool,
    /// The placed free camera changed; a change of timeline mode giving it back to the shot does not count.
    pub free_camera: bool,
    /// The timeline started playing.
    pub playback_started: bool,
}

/// Who moved what since it was last read: the sources of each camera's moves (each once), and whether the
/// timeline's playback started.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Moved {
    pub main: Vec<Source>,
    pub free: Vec<Source>,
    pub playback_started: bool,
}

impl Moved {
    /// `source`'s change moved what `changed` says.
    pub fn note(&mut self, source: &Source, changed: Changed) {
        if changed.main_camera && !self.main.contains(source) {
            self.main.push(source.clone());
        }
        if changed.free_camera && !self.free.contains(source) {
            self.free.push(source.clone());
        }
        self.playback_started |= changed.playback_started;
    }
}

/// A follow-up of a change, run by `App::send` once `update` returns.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum After {
    /// Tell the feature of the tab shown it was selected: the tab once the follow-ups before this one ran (a
    /// change of demonstration they finish may have put another tab up).
    SelectFeature,
    /// The slider of a view a feature adds set that view's value.
    FeatureValue {
        view: ViewId,
        key: &'static str,
        value: f32,
    },
    /// Every feature sees the change of demonstration, then `Change::SettleDemo` finishes it.
    DemoSelected {
        old: Box<crate::shot::ShotState>,
        old_defaults: Box<crate::shot::ShotState>,
        defaults: Box<crate::shot::ShotState>,
    },
    /// A change asked while a follow-up was waiting: it runs after it, in the order it was asked.
    Then(Change),
}
