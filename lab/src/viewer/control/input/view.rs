//! What input reads from the viewer: the model and the frame last drawn, read-only.

use crate::camera::{FreeCamera, OrbitCamera};
use crate::frame::FrameContent;
use crate::renderer::Renderer;
use crate::shot::{ShotState, Timeline};
use crate::view::ViewId;
use crate::viewer::{CameraTarget, Model};
use glam::Vec2;

/// The viewer as input reads it.
pub(crate) struct InputView<'a> {
    pub model: &'a Model,
    /// The loaded timeline and the inspector key a read draws: what the rendered state is made from.
    pub timeline: Option<&'a Timeline>,
    pub inspecting: Option<&'a str>,
    /// The renderer, for the gizmo: the scene's entities and the viewport's pixels.
    pub renderer: Option<&'a Renderer>,
    /// The content of the frame last drawn (its camera projects the gizmo).
    pub last_content: Option<&'a FrameContent>,
    /// The views as last drawn (src/view.rs), back to front, in canvas points.
    pub views: &'a [(ViewId, egui::Rect)],
    /// The views stacked over the main one: each one's name and camera as last drawn.
    pub overs: &'a [(ViewId, &'static str, OrbitCamera)],
    /// The insets last drawn: where each is, its picture, and its click handler.
    pub last_insets: &'a [crate::ui::InsetArea],
    /// Window pixels per canvas point, and the viewport's height in pixels.
    pub scale: f32,
    pub viewport_height: f32,
    /// The viewer's windows have the pointer (it is over the chrome, not the views).
    pub ui_has_pointer: bool,
    /// A feature shows something full screen over the viewer (the DAG, the knowledge graph).
    pub covered: bool,
    /// The camera the intro has got to while it still glides: where the user's camera moves start from.
    pub intro_camera: Option<OrbitCamera>,
}

impl InputView<'_> {
    pub fn to_egui(&self, p: Vec2) -> egui::Pos2 {
        egui::pos2(p.x / self.scale, p.y / self.scale)
    }

    /// The view on top under `window_px` (src/view.rs), and where it is (canvas points).
    pub fn view_at(&self, window_px: Vec2) -> Option<(ViewId, egui::Rect)> {
        let point = self.to_egui(window_px);
        self.views
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(point))
            .copied()
    }

    /// The camera the pointer moves over `view` (none: the main one): a view's own when it is stacked over the
    /// main one, else the main camera where the intro has got to.
    pub fn camera_of(&self, view: Option<ViewId>) -> (CameraTarget, OrbitCamera) {
        let over = view.and_then(|v| self.overs.iter().find(|(id, _, _)| *id == v));
        match over {
            Some((_, name, camera)) => (CameraTarget::Over(name), *camera),
            None => (
                CameraTarget::Main,
                self.intro_camera.unwrap_or(self.model.shot().camera),
            ),
        }
    }

    /// The free camera the user moves: theirs, else the shown one.
    pub fn free_camera_moved(&self) -> FreeCamera {
        self.model
            .free_view()
            .unwrap_or_else(|| self.render_state().free_camera)
    }

    /// The state that is rendered (src/viewer/model.rs `Model::render_state`).
    pub fn render_state(&self) -> ShotState {
        self.model.render_state(self.timeline, self.inspecting)
    }

    /// Paused on a 2D scene of the timeline.
    pub fn paused_page(&self) -> bool {
        self.model.paused_page(self.timeline)
    }

    /// Paused on a 2D scene of the timeline that shows a diagram.
    pub fn paused_diagram(&self) -> bool {
        self.model.paused_diagram(self.timeline)
    }

    /// How near a gizmo's handle the pointer takes it, in viewport pixels.
    pub fn gizmo_reach(&self) -> f32 {
        crate::gizmo::REACH * self.renderer.map_or(1.0, |r| r.frame_layout().scale)
    }
}
