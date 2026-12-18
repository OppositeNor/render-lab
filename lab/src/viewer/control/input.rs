//! The input controller: what the keyboard and the pointer hold between events (the cursor, a drag, the held
//! keys, the fly camera's speed, the gizmo's hover and drag, the modifiers) and the events egui gets. It reads
//! the viewer through an `InputView` and answers with messages for `update` and intents for the viewer; it
//! writes neither.

use crate::camera::{OrbitCamera, Projector};
use crate::view::ViewId;
use crate::viewer::{CameraTarget, Change, GestureId, Msg};
use glam::Vec2;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, PhysicalKey};

mod view;

pub(crate) use view::InputView;

/// The fly camera (the right button held; its keys are src/bindings.rs's): its speed in metres a second at
/// first and its range (the wheel changes it while flying), and how much faster Shift moves it.
const FLY_SPEED: f32 = 2.5;
const FLY_SPEED_MIN: f32 = 0.1;
const FLY_SPEED_MAX: f32 = 50.0;
const FLY_SHIFT: f32 = 3.0;

/// A press held down: the button, the view it is on, and how far it has moved.
#[derive(Clone)]
struct Drag {
    button: MouseButton,
    /// The view pressed on (src/view.rs): the drag moves its camera, the click goes to it.
    view: ViewId,
    last: Vec2,
    moved: f32,
    /// A press on an inset's picture with a click handler: the handler and
    /// the picture (canvas points); the drag moves the picked point.
    inset: Option<(String, egui::Rect)>,
    /// The gesture its moves carry, from the press to the release.
    gesture: GestureId,
}

/// What input asks of the viewer itself, not of the model.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Intent {
    /// Esc: the viewer closes, back to the homepage.
    Close,
    /// Esc over what a feature shows full screen: the feature stops covering the viewer.
    Uncover,
    /// An inset's click handler run at `point` (canvas points), clamped to its picture.
    RunClick {
        handler: String,
        picture: egui::Rect,
        point: egui::Pos2,
    },
    /// A click on the scene of `view` at `at` (window pixels): the scene's click handler picks there.
    PickScene { at: Vec2, view: ViewId },
}

/// What one event asks: messages for `update`, sent first, then intents for the viewer, in order.
#[derive(Default)]
pub(crate) struct InputOut {
    pub msgs: Vec<Msg>,
    pub intents: Vec<Intent>,
}

impl InputOut {
    fn msg(change: Change) -> Self {
        InputOut {
            msgs: vec![Msg::user(change)],
            intents: Vec::new(),
        }
    }

    /// The messages as changes of the drag `gesture`.
    fn in_gesture(mut self, gesture: GestureId) -> Self {
        for msg in &mut self.msgs {
            msg.gesture = Some(gesture);
        }
        self
    }

    fn intent(intent: Intent) -> Self {
        InputOut {
            msgs: Vec::new(),
            intents: vec![intent],
        }
    }
}

/// What input holds between events.
pub(crate) struct InputController {
    cursor: Vec2,
    drag: Option<Drag>,
    /// The keys held down (the fly camera's movement).
    held: Vec<KeyCode>,
    /// The fly camera's speed in metres a second.
    fly_speed: f32,
    /// The gizmo's handle under the pointer, and the drag of one (src/gizmo.rs) with the entity it moves.
    gizmo_hover: Option<crate::gizmo::Handle>,
    gizmo_drag: Option<(crate::gizmo::Drag, crate::entity::Entity, GestureId)>,
    modifiers: egui::Modifiers,
    egui_events: Vec<egui::Event>,
    /// The next drag's gesture number.
    next_gesture: u64,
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
            next_gesture: 1,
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
        self.gizmo_drag.as_ref().map(|(d, _, _)| d.handle)
    }

    /// A selection made: the hovered handle was on the gizmo of the entity selected before (`gizmo_shape`).
    pub(crate) fn selected(&mut self) {
        self.gizmo_hover = None;
    }

    /// A press starts a drag: a new gesture, which its moves carry until the release.
    fn open_gesture(&mut self) -> GestureId {
        self.next_gesture += 1;
        GestureId(self.next_gesture - 1)
    }

    /// An event for egui's next frame.
    pub(crate) fn push_egui(&mut self, event: egui::Event) {
        self.egui_events.push(event);
    }

    /// The events egui gets this frame, taken.
    pub(crate) fn take_egui_events(&mut self) -> Vec<egui::Event> {
        std::mem::take(&mut self.egui_events)
    }

    /// A key pressed (not a repeat) while egui does not take the keyboard: the viewer's shortcuts.
    pub(crate) fn key(&self, code: KeyCode, v: &InputView) -> InputOut {
        use crate::bindings as b;
        // The help card open, Esc closes it, and F1 toggles it whatever covers the viewer.
        if code == b::HELP || (code == b::BACK && v.model.help()) {
            return InputOut::msg(Change::ToggleHelp);
        }
        // What a feature shows full screen (the DAG, the knowledge graph) takes the keys; Esc closes it.
        if v.covered {
            if code == b::BACK {
                return InputOut::intent(Intent::Uncover);
            }
            return InputOut::default();
        }
        // The keys choose among the shown scene's demonstrations.
        let investigation = crate::investigation::current();
        let demos = investigation.scene_demos(investigation.demo_scene(v.model.shot().demo));
        if let Some(d) = b::DEMOS
            .iter()
            .position(|k| *k == code)
            .and_then(|i| demos.get(i))
        {
            return InputOut::msg(Change::SelectDemo(*d));
        }
        // Flying (the right button held), the movement keys are the camera's.
        if self.flying(v).is_some() && b::FLY_KEYS.contains(&code) {
            return InputOut::default();
        }
        let skip = crate::viewer::SKIP_SECONDS;
        let change = match code {
            b::PLAY => Change::TogglePlay,
            b::SKIP_BACK if v.model.timeline_mode() => Change::Skip(-skip),
            b::SKIP_ON if v.model.timeline_mode() => Change::Skip(skip),
            // Shift+Right is left to the features (it nudges the experiment's wipe).
            b::STEP if self.modifiers.shift => return InputOut::default(),
            b::STEP | b::STEP_ALSO => Change::Step,
            b::RESET => Change::Reset,
            b::TIMELINE => Change::ToggleTimeline,
            b::FREE_CAMERA => Change::ToggleFreeCamera,
            b::FOCUS => return focus_selected(v).map_or_else(InputOut::default, InputOut::msg),
            b::BACK => return InputOut::intent(Intent::Close),
            _ => return InputOut::default(),
        };
        InputOut::msg(change)
    }

    /// A cursor move in window pixels, for egui and the 3D view.
    pub(crate) fn cursor_moved(&mut self, p: Vec2, v: &InputView) -> InputOut {
        self.egui_events
            .push(egui::Event::PointerMoved(v.to_egui(p)));
        self.pointer_move(p, v)
    }

    /// A mouse button pressed or let go where the cursor is, for egui and the 3D view.
    pub(crate) fn mouse_button(
        &mut self,
        button: MouseButton,
        pressed: bool,
        v: &InputView,
    ) -> InputOut {
        if let Some(b) = crate::window::pointer_button(button) {
            self.egui_events.push(egui::Event::PointerButton {
                pos: v.to_egui(self.cursor),
                button: b,
                pressed,
                modifiers: self.modifiers,
            });
        }
        if pressed {
            self.pointer_down(button, self.cursor, v)
        } else {
            self.pointer_up(button, self.cursor, v)
        }
    }

    fn pointer_down(&mut self, button: MouseButton, at: Vec2, v: &InputView) -> InputOut {
        if v.ui_has_pointer {
            return InputOut::default();
        }
        let Some((view, _)) = v.view_at(at) else {
            return InputOut::default();
        };
        // A press on the selected entity's gizmo drags its handle (src/gizmo.rs), the intro stopped first.
        if button == MouseButton::Left
            && let Some(drag) = gizmo_at(v, at)
        {
            let (drag, entity) = drag;
            let gesture = self.open_gesture();
            self.gizmo_drag = Some((drag, entity, gesture));
            return InputOut::msg(Change::EndIntro).in_gesture(gesture);
        }
        // A left press on a picture with a click handler picks there at once,
        // and dragging keeps picking under the cursor.
        let point = v.to_egui(at);
        let inset = (button == MouseButton::Left && !v.model.timeline_playing())
            .then(|| v.last_insets.iter().rev().find(|i| i.frame.contains(point)))
            .flatten()
            .and_then(|i| {
                i.click
                    .clone()
                    .filter(|_| i.picture.contains(point))
                    .map(|h| (h, i.picture))
            });
        let out = match &inset {
            Some((handler, picture)) => InputOut::intent(Intent::RunClick {
                handler: handler.clone(),
                picture: *picture,
                point,
            }),
            None => InputOut::default(),
        };
        let gesture = self.open_gesture();
        self.drag = Some(Drag {
            button,
            view,
            last: at,
            moved: 0.0,
            inset,
            gesture,
        });
        out
    }

    fn pointer_move(&mut self, at: Vec2, v: &InputView) -> InputOut {
        self.cursor = at;
        if let Some((drag, entity, gesture)) = &self.gizmo_drag {
            return drag_gizmo(v, drag, entity, at).in_gesture(*gesture);
        }
        let Some(drag) = self.drag.as_mut() else {
            self.gizmo_hover = if v.ui_has_pointer {
                None
            } else {
                gizmo_shape(v, at).and_then(|(shape, _, pixel)| shape.hit(pixel, v.gizmo_reach()))
            };
            return InputOut::default();
        };
        let delta = at - drag.last;
        drag.moved += delta.length();
        drag.last = at;
        let drag = drag.clone();
        if let Some((handler, picture)) = drag.inset {
            // A picture picked keeps picking, but not over a playing timeline's views (the free camera's aside).
            if v.model.timeline_playing() && drag.view != ViewId::FREE {
                return InputOut::default();
            }
            let point = v.to_egui(at);
            return InputOut::intent(Intent::RunClick {
                handler,
                picture,
                point,
            });
        }
        // A paused diagram takes the pointer itself (src/diagram.rs): the camera keeps its place.
        if v.paused_diagram() {
            return InputOut::default();
        }
        let height = v.viewport_height;
        // Left orbits (Shift: pans), middle pans; held right flies: the pointer turns the view about the eye.
        let shift = self.modifiers.shift;
        let moved = move_camera(v, drag.view, |camera| match drag.button {
            crate::bindings::ORBIT if shift => camera.pan(delta, height),
            crate::bindings::ORBIT => camera.orbit(delta),
            crate::bindings::FLY => camera.look(delta),
            crate::bindings::PAN => camera.pan(delta, height),
            _ => {}
        });
        moved.in_gesture(drag.gesture)
    }

    fn pointer_up(&mut self, button: MouseButton, at: Vec2, v: &InputView) -> InputOut {
        if button == MouseButton::Left && self.gizmo_drag.take().is_some() {
            return InputOut::default();
        }
        let Some(drag) = self.drag.take() else {
            return InputOut::default();
        };
        // A press on a picture already picked, and its drag kept picking.
        if drag.inset.is_some() {
            return InputOut::default();
        }
        if drag.button == button && button == MouseButton::Left && drag.moved < 4.0 {
            // A paused diagram takes its clicks itself (src/diagram.rs).
            if v.paused_diagram() {
                return InputOut::default();
            }
            // A click focuses the view it is on (when there are several): the dock acts on it.
            return InputOut {
                msgs: vec![Msg::user(Change::SetFocus(drag.view))],
                intents: vec![Intent::PickScene {
                    at,
                    view: drag.view,
                }],
            };
        }
        InputOut::default()
    }

    /// The view a held right button flies (src/camera.rs `OrbitCamera::fly`), if any: WASD move along the view,
    /// Q and E down and up the world's Y; Shift faster.
    pub(crate) fn flying(&self, v: &InputView) -> Option<ViewId> {
        self.fly_drag(v).map(|d| d.view)
    }

    /// The held right button's drag the fly camera moves with, if any.
    fn fly_drag(&self, v: &InputView) -> Option<&Drag> {
        self.drag
            .as_ref()
            .filter(|d| d.button == crate::bindings::FLY && d.inset.is_none())
            .filter(|d| d.view == ViewId::FREE || !v.model.timeline_playing())
    }

    /// One frame of the fly camera: `dt` seconds of the held keys' motion.
    pub(crate) fn fly(&self, dt: f32, v: &InputView) -> InputOut {
        let Some(&Drag { view, gesture, .. }) = self.fly_drag(v) else {
            return InputOut::default();
        };
        use crate::bindings as b;
        let held = |code: KeyCode| self.held.contains(&code) as i32 as f32;
        let axis = glam::Vec3::new(
            held(b::FLY_RIGHT) - held(b::FLY_LEFT),
            held(b::FLY_UP) - held(b::FLY_DOWN),
            held(b::FLY_FORWARD) - held(b::FLY_BACK),
        );
        if axis == glam::Vec3::ZERO {
            return InputOut::default();
        }
        let speed = self.fly_speed
            * if self.modifiers.shift {
                FLY_SHIFT
            } else {
                1.0
            };
        let step = axis.normalize() * speed * dt;
        move_camera(v, view, |camera| camera.fly(step)).in_gesture(gesture)
    }

    /// The wheel turned by `steps`: the fly speed while flying, else a zoom of the camera under the cursor.
    pub(crate) fn wheel(&mut self, steps: f32, v: &InputView) -> InputOut {
        // Flying, the wheel sets the fly speed.
        if self.flying(v).is_some() {
            self.fly_speed =
                (self.fly_speed * 1.2f32.powf(steps)).clamp(FLY_SPEED_MIN, FLY_SPEED_MAX);
            return InputOut::default();
        }
        // A paused diagram zooms itself (src/diagram.rs).
        if v.paused_diagram() {
            return InputOut::default();
        }
        let under = v.view_at(self.cursor).map(|(view, _)| view);
        if under == Some(ViewId::FREE) && !v.ui_has_pointer {
            move_camera(v, ViewId::FREE, |camera| camera.zoom(steps))
        } else if !v.ui_has_pointer {
            // Over a view with a camera of its own, the wheel zooms that camera; elsewhere the main one.
            let (target, mut camera) = v.camera_of(under);
            camera.zoom(steps);
            InputOut::msg(Change::MoveCamera { target, camera })
        } else {
            InputOut::default()
        }
    }

    /// Keys for a number field being typed into (a slider's value).
    pub(crate) fn egui_key(&mut self, event: &winit::event::KeyEvent) {
        let pressed = event.state == ElementState::Pressed;
        let key = match event.physical_key {
            PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter) => Some(egui::Key::Enter),
            PhysicalKey::Code(KeyCode::Escape) => Some(egui::Key::Escape),
            PhysicalKey::Code(KeyCode::Backspace) => Some(egui::Key::Backspace),
            PhysicalKey::Code(KeyCode::Delete) => Some(egui::Key::Delete),
            PhysicalKey::Code(KeyCode::ArrowLeft) => Some(egui::Key::ArrowLeft),
            PhysicalKey::Code(KeyCode::ArrowRight) => Some(egui::Key::ArrowRight),
            PhysicalKey::Code(KeyCode::Home) => Some(egui::Key::Home),
            PhysicalKey::Code(KeyCode::End) => Some(egui::Key::End),
            PhysicalKey::Code(KeyCode::Tab) => Some(egui::Key::Tab),
            PhysicalKey::Code(KeyCode::KeyA) if self.modifiers.command => Some(egui::Key::A),
            _ => None,
        };
        if let Some(key) = key {
            self.egui_events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: event.repeat,
                modifiers: self.modifiers,
            });
        }
        if let (true, Some(text)) = (pressed, &event.text)
            && !text.chars().any(char::is_control)
        {
            self.egui_events.push(egui::Event::Text(text.to_string()));
        }
    }
}

/// Change the camera of `view`: the free camera on its view, a view stacked over the main one its own
/// (src/view.rs; the main camera keeps its place), else the main camera. `update` stops the intro first.
fn move_camera(v: &InputView, view: ViewId, change: impl FnOnce(&mut OrbitCamera)) -> InputOut {
    let (target, mut camera) = if view == ViewId::FREE {
        (CameraTarget::Free, v.free_camera_moved().orbit())
    } else {
        v.camera_of(Some(view))
    };
    change(&mut camera);
    InputOut::msg(Change::MoveCamera { target, camera })
}

/// F: the camera turned to the selected entity (the Scene window's Focus), its distance kept.
fn focus_selected(v: &InputView) -> Option<Change> {
    let renderer = v.renderer?;
    let entity = crate::entity::list(v.model.shot(), &renderer.statics)
        .into_iter()
        .find(|e| Some(&e.id) == v.model.selected())?;
    let mut camera = v.model.shot().camera;
    camera.target = entity.at.to_array();
    Some(Change::SetCamera(camera))
}

/// The selected entity's gizmo as the view under `at` shows it (src/gizmo.rs), the entity, and the
/// viewport pixel at `at`: in the view on screen (the free camera's while it is on), outside a playing
/// timeline, for an entity that shows and may move.
pub(crate) fn gizmo_shape(
    v: &InputView,
    at: Vec2,
) -> Option<(crate::gizmo::Shape, crate::entity::Entity, Vec2)> {
    if v.model.timeline_playing() || v.paused_page() {
        return None;
    }
    let renderer = v.renderer?;
    let content = v.last_content?;
    let shown = if v.render_state().free_camera.on {
        ViewId::FREE
    } else {
        ViewId::MAIN
    };
    if v.view_at(at)?.0 != shown || v.views.len() > 2 {
        return None;
    }
    let entity = crate::entity::list(v.model.shot(), &renderer.statics)
        .into_iter()
        .find(|e| Some(&e.id) == v.model.selected() && e.movable() && e.visible)?;
    let layout = renderer.frame_layout();
    let pixel = layout.target_to_viewport_pixel(at);
    let projector = Projector::new(&content.uniforms.camera);
    let mode = if entity.yaw.is_some() {
        v.model.gizmo_mode()
    } else {
        crate::gizmo::Mode::Move
    };
    let shape = crate::gizmo::shape(
        &projector,
        entity.at,
        mode,
        crate::gizmo::ARM * layout.scale,
    )?;
    Some((shape, entity, pixel))
}

/// A drag of the gizmo's handle under `at`, if there is one.
fn gizmo_at(v: &InputView, at: Vec2) -> Option<(crate::gizmo::Drag, crate::entity::Entity)> {
    let (shape, entity, pixel) = gizmo_shape(v, at)?;
    let handle = shape.hit(pixel, v.gizmo_reach())?;
    Some((
        crate::gizmo::Drag {
            handle,
            at: entity.at,
            yaw: entity.yaw_degrees,
            scale: entity.scale_factor,
            start: pixel,
            center: shape.center,
        },
        entity,
    ))
}

/// The gizmo's drag with the pointer at `at`: the entity's values set where it puts them, each within
/// its range.
fn drag_gizmo(
    v: &InputView,
    drag: &crate::gizmo::Drag,
    entity: &crate::entity::Entity,
    at: Vec2,
) -> InputOut {
    let (Some(content), Some(renderer)) = (v.last_content, v.renderer) else {
        return InputOut::default();
    };
    let projector = Projector::new(&content.uniforms.camera);
    let pixel = renderer.frame_layout().target_to_viewport_pixel(at);
    let (to, yaw, scale) = crate::gizmo::dragged(&projector, drag, pixel);
    let mut set: Vec<(&'static str, f32)> = Vec::new();
    if let Some(keys) = entity.position {
        set.extend(keys.iter().zip(to.to_array()).map(|(k, v)| (*k, v)));
    }
    if let Some(key) = entity.yaw {
        set.push((key, (yaw + 180.0).rem_euclid(360.0) - 180.0));
    }
    if let Some(key) = entity.scale {
        set.push((key, scale));
    }
    let mut out = InputOut::default();
    // The values as the messages before leave them (each with those linked to it), for the next one's check.
    let mut values = v.model.shot().clone();
    let investigation = crate::investigation::current();
    for (key, value) in set {
        // Each value the gizmo moves stays in its range, and is set only when it changes.
        let value = crate::values::entry(key)
            .and_then(|e| e.range_of(crate::values::component(e, key)))
            .map_or(value, |(lo, hi)| value.clamp(lo, hi));
        if values.try_get(key).is_none_or(|old| old.f32() != value) {
            values.set(key, value);
            for (k, linked) in investigation.linked_params(key, value) {
                values.set(k, linked);
            }
            let key = key.to_string();
            out.msgs
                .push(Msg::user(Change::SetLiveValue { key, value }));
        }
    }
    out
}

#[cfg(test)]
mod tests;
