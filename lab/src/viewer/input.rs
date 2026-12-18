//! Input's glue: the viewer read as an `InputView`, the input controller (src/viewer/control/input.rs) given
//! each event, and what it answers done: its messages sent through `update`, its intents run (an inset's
//! click handler, a scene's pick, Esc's close and uncover).

use super::*;
use control::input::{InputOut, InputView, Intent};

impl App {
    /// The viewer as input reads it. Without a renderer it has no views, so the pointer is over nothing.
    fn input_view(&self) -> InputView<'_> {
        let renderer = self.renderer.as_ref();
        InputView {
            model: &self.model,
            timeline: self.timeline.as_ref(),
            inspecting: self.inspecting.as_deref(),
            renderer,
            last_content: self.last_content.as_ref(),
            views: renderer.map_or(&[], |r| r.frame_views()),
            overs: renderer.map_or(&[], |r| &r.last_overs),
            last_insets: &self.last_insets,
            scale: renderer.map_or(1.0, |r| r.layout().scale),
            viewport_height: renderer
                .map_or(0.0, |r| r.frame_layout().viewport_size_px()[1] as f32),
            ui_has_pointer: self.ui_has_pointer,
            covered: self.features.covered(self.model.shot()),
            intro_camera: self.intro.map(|(intro, started)| {
                intro.camera(self.model.shot().camera, started.elapsed().as_secs_f32())
            }),
        }
    }

    /// Give the input controller an event, with the viewer to read, then do what it answers.
    fn with_input(
        &mut self,
        event_loop: Option<&ActiveEventLoop>,
        event: impl FnOnce(&mut InputController, &InputView) -> InputOut,
    ) {
        let mut input = std::mem::take(&mut self.input);
        let out = event(&mut input, &self.input_view());
        self.input = input;
        self.run_input(out, event_loop);
    }

    /// What input answered: its messages sent through `update` (a refusal ignored, as the UI's are), then its
    /// intents run, in order.
    fn run_input(&mut self, out: InputOut, event_loop: Option<&ActiveEventLoop>) {
        for msg in out.msgs {
            let _ = self.send(msg);
        }
        for intent in out.intents {
            match intent {
                Intent::Close => {
                    // Without the event loop (a snapshot's synthetic key), Esc does nothing.
                    if let Some(el) = event_loop {
                        self.exit = ViewerExit::Back;
                        el.exit();
                    }
                }
                Intent::Uncover => self.features.uncover(self.model.shot()),
                Intent::RunClick {
                    handler,
                    picture,
                    point,
                } => self.run_inset_click(&handler, picture, point),
                Intent::PickScene { at, view } => self.click(at, view),
            }
        }
    }

    pub fn key(&mut self, code: KeyCode, event_loop: Option<&ActiveEventLoop>) {
        self.with_input(event_loop, |input, v| input.key(code, v));
    }

    /// A cursor move in window pixels, for egui and the 3D view.
    pub fn cursor_moved(&mut self, p: Vec2) {
        self.with_input(None, |input, v| input.cursor_moved(p, v));
    }

    pub fn mouse_button(&mut self, button: MouseButton, pressed: bool) {
        self.with_input(None, |input, v| input.mouse_button(button, pressed, v));
    }

    pub fn wheel(&mut self, steps: f32) {
        self.with_input(None, |input, v| input.wheel(steps, v));
    }

    /// One frame of the fly camera: `dt` seconds of the held keys' motion.
    pub(super) fn fly_step(&mut self, dt: f32) {
        self.with_input(None, |input, v| input.fly(dt, v));
    }

    /// Keys for a number field being typed into (a slider's value).
    pub(super) fn egui_key(&mut self, event: &winit::event::KeyEvent) {
        self.input.egui_key(event);
    }

    /// A view stacked over the main one (src/view.rs): its name and its camera as last drawn.
    pub(super) fn over_camera(
        &self,
        view: ViewId,
    ) -> Option<(&'static str, crate::camera::OrbitCamera)> {
        self.renderer
            .as_ref()?
            .last_overs
            .iter()
            .find(|(id, _, _)| *id == view)
            .map(|(_, name, camera)| (*name, *camera))
    }

    /// The selected entity's gizmo under `at` (src/viewer/control/input.rs `gizmo_shape`).
    pub(super) fn gizmo_shape(
        &self,
        at: Vec2,
    ) -> Option<(crate::gizmo::Shape, crate::entity::Entity, Vec2)> {
        control::input::gizmo_shape(&self.input_view(), at)
    }

    fn to_egui(&self, p: Vec2) -> egui::Pos2 {
        let scale = self.renderer().layout().scale;
        egui::pos2(p.x / scale, p.y / scale)
    }

    /// Run an inset's click handler at `point` (canvas points), clamped to its picture.
    fn run_inset_click(&mut self, handler: &str, picture: egui::Rect, point: egui::Pos2) {
        let Some(content) = &self.last_content else {
            return;
        };
        let shown = self.render_state();
        let Some(renderer) = &self.renderer else {
            return;
        };
        let uv =
            ((point - picture.min) / picture.size()).clamp(egui::Vec2::ZERO, egui::vec2(1.0, 1.0));
        // The handler runs on a copy of the state, which then replaces it if it changed.
        let mut state = self.model.shot().clone();
        let mut frame = crate::actions::ClickFrame {
            shown: &shown,
            state: &mut state,
            uv: Vec2::new(uv.x, uv.y),
            content,
            statics: &renderer.statics,
        };
        // The scripts' handler of that name, else the investigation's code's.
        if crate::script::runtime::click(handler, &mut frame).is_none()
            && let Err(e) = (investigation::current().actions().click)(handler, &mut frame)
        {
            eprintln!("click on an image: {e}");
        }
        self.clicked(state);
    }

    /// The state a click handler left (on a copy): it becomes the live one if it changed.
    fn clicked(&mut self, state: ShotState) {
        if state != *self.model.shot() {
            let _ = self.send(Msg::user(Change::SetClickedShot(Box::new(state))));
        }
    }

    /// A click on the scene of `view` at `at` (window pixels): the scene's click handler picks there.
    fn click(&mut self, at: Vec2, view: ViewId) {
        let Some((_, rect)) = self.input_view().view_at(at).filter(|(v, _)| *v == view) else {
            return;
        };
        // The view's content: the free camera's frame on its view, else the main view's.
        let content = match view {
            ViewId::FREE => self.last_content.as_ref(),
            _ => self
                .last_main_content
                .as_ref()
                .or(self.last_content.as_ref()),
        };
        let Some(content) = content else { return };
        // The pixel of the view's own frame (its picture may be shown smaller, as the main view in a corner).
        let point = self.to_egui(at);
        let uv = (point - rect.min) / rect.size();
        let size = content.uniforms.camera.viewport_size;
        let pixel = Vec2::new(uv.x * size[0], uv.y * size[1]);
        let shown = self.render_state();
        let Some(renderer) = &self.renderer else {
            return;
        };
        // An inset covers the scene behind it; a click on the picture of one
        // with a click handler (`PictureInset::click`) runs the handler.
        if self
            .last_insets
            .iter()
            .rev()
            .any(|i| i.frame.contains(point))
        {
            return;
        }
        // The scripts' `scene` click handler, else the investigation's code's, on a copy of the state.
        let mut state = self.model.shot().clone();
        let mut frame = crate::actions::ClickFrame {
            shown: &shown,
            state: &mut state,
            uv: Vec2::new(uv.x, uv.y),
            content,
            statics: &renderer.statics,
        };
        if crate::script::runtime::click("scene", &mut frame).is_none() {
            let projector = Projector::new(&content.uniforms.camera);
            investigation::current().click(
                &shown,
                &mut state,
                content,
                &renderer.statics,
                &projector,
                pixel,
            );
        }
        self.clicked(state);
    }
}
