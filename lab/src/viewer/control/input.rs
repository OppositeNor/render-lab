//! The input controller: what the keyboard and the pointer hold between events (the cursor, a drag, the held
//! keys, the fly camera's speed, the gizmo's hover and drag, the modifiers) and the events egui gets.

use crate::view::ViewId;
use glam::Vec2;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// The fly camera (the right button held; its keys are src/bindings.rs's): its speed in metres a second at
/// first and its range (the wheel changes it while flying), and how much faster Shift moves it.
const FLY_SPEED: f32 = 2.5;
pub(in crate::viewer) const FLY_SPEED_MIN: f32 = 0.1;
pub(in crate::viewer) const FLY_SPEED_MAX: f32 = 50.0;
pub(in crate::viewer) const FLY_SHIFT: f32 = 3.0;

/// A press held down: the button, the view it is on, and how far it has moved.
#[derive(Clone)]
pub(in crate::viewer) struct Drag {
    pub button: MouseButton,
    /// The view pressed on (src/view.rs): the drag moves its camera, the click goes to it.
    pub view: ViewId,
    pub last: Vec2,
    pub moved: f32,
    /// A press on an inset's picture with a click handler: the handler and
    /// the picture (canvas points); the drag moves the picked point.
    pub inset: Option<(String, egui::Rect)>,
}

/// What input holds between events.
pub(crate) struct InputController {
    pub(in crate::viewer) cursor: Vec2,
    pub(in crate::viewer) drag: Option<Drag>,
    /// The keys held down (the fly camera's movement).
    pub(in crate::viewer) held: Vec<KeyCode>,
    /// The fly camera's speed in metres a second.
    pub(in crate::viewer) fly_speed: f32,
    /// The gizmo's handle under the pointer, and the drag of one (src/gizmo.rs) with the entity it moves.
    pub(in crate::viewer) gizmo_hover: Option<crate::gizmo::Handle>,
    pub(in crate::viewer) gizmo_drag: Option<(crate::gizmo::Drag, crate::entity::Entity)>,
    pub(in crate::viewer) modifiers: egui::Modifiers,
    egui_events: Vec<egui::Event>,
}

impl Default for InputController {
    fn default() -> Self {
        InputController {
            cursor: Vec2::ZERO,
            drag: None,
            held: Vec::new(),
            fly_speed: FLY_SPEED,
            gizmo_hover: None,
            gizmo_drag: None,
            modifiers: egui::Modifiers::default(),
            egui_events: Vec::new(),
        }
    }
}

impl InputController {
    /// A key pressed or let go: the held keys (the fly camera's movement) follow it.
    pub(crate) fn key_state(&mut self, code: KeyCode, pressed: bool) {
        self.held.retain(|k| *k != code);
        if pressed {
            self.held.push(code);
        }
    }

    /// The window lost focus: keys released meanwhile would stay held.
    pub(crate) fn focus_lost(&mut self) {
        self.held.clear();
    }

    /// The modifier keys as the window last told them.
    pub(crate) fn set_modifiers(&mut self, modifiers: egui::Modifiers) {
        self.modifiers = modifiers;
    }

    /// The modifier keys held.
    pub(crate) fn modifiers(&self) -> egui::Modifiers {
        self.modifiers
    }

    /// The fly camera's speed in metres a second.
    pub(crate) fn fly_speed(&self) -> f32 {
        self.fly_speed
    }

    /// The gizmo's handle under the pointer.
    pub(crate) fn gizmo_hover(&self) -> Option<crate::gizmo::Handle> {
        self.gizmo_hover
    }

    /// The gizmo's handle being dragged.
    pub(crate) fn gizmo_active(&self) -> Option<crate::gizmo::Handle> {
        self.gizmo_drag.as_ref().map(|(d, _)| d.handle)
    }

    /// An event for egui's next frame.
    pub(crate) fn push_egui(&mut self, event: egui::Event) {
        self.egui_events.push(event);
    }

    /// The events egui gets this frame, taken.
    pub(crate) fn take_egui_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.egui_events)
    }
}
