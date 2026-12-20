//! What `update` asks of the viewer besides the model: leaving, writing the layout, and a demonstration's
//! defaults without a renderer.

use super::*;
use crate::config::ViewerLayout;
use crate::ui::windows::{Dock, WindowFrame, WindowId};

#[test]
fn home_stops_the_narration_then_leaves() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let outcome = parts.outcome(&mut m, Source::User, Change::Home).unwrap();
        assert_eq!(
            outcome.effects,
            [Effect::StopAudio, Effect::Exit(ViewerExit::Back)]
        );
    });
}

#[test]
fn saving_the_layout_without_a_drawn_frame_writes_it_as_it_is() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let layout = m.layout();
        let outcome = parts
            .outcome(&mut m, Source::User, Change::SaveLayout)
            .unwrap();
        assert_eq!(outcome.effects, [Effect::SaveLayout(layout)]);
        assert_eq!(m.layout(), layout);
    });
}

#[test]
fn resetting_the_layout_writes_the_default() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let moved = Change::Window(
            WindowId::Controls,
            crate::ui::WindowChange::Drop(Dock::Float),
        );
        parts.send(&mut m, moved).unwrap();
        assert_ne!(m.layout(), ViewerLayout::default());
        let outcome = parts
            .outcome(&mut m, Source::User, Change::ResetLayout)
            .unwrap();
        assert_eq!(
            outcome.effects,
            [Effect::SaveLayout(ViewerLayout::default())]
        );
        assert_eq!(m.layout(), ViewerLayout::default());
    });
}

#[test]
fn saving_the_layout_keeps_the_drawn_docked_sizes_and_rounds_the_floats() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut layout = ViewerLayout::default();
        layout.windows[WindowId::Scene.index()].float = [10.4, 20.6, 300.2, 400.7];
        let mut m = Model::new(
            Opening {
                layout,
                ..opening()
            },
            1,
        );
        // The Controls window was drawn docked left, 301.4 points wide.
        let mut drawn = crate::ui::Layout::new(1920, 1080);
        let frame = egui::Rect::from_min_size(egui::pos2(0.0, 40.0), egui::vec2(301.4, 900.0));
        drawn.windows[WindowId::Controls.index()] = Some(WindowFrame {
            id: WindowId::Controls,
            frame,
            title: frame,
            body: frame,
            dock: Dock::Left,
            collapsed: false,
            wide: false,
        });
        parts.drawn = Some(drawn);
        let outcome = parts
            .outcome(&mut m, Source::User, Change::SaveLayout)
            .unwrap();
        let mut saved = layout;
        saved.windows[WindowId::Scene.index()].float = [10.0, 21.0, 300.0, 401.0];
        saved.windows[WindowId::Controls.index()].size = 301.0;
        assert_eq!(outcome.effects, [Effect::SaveLayout(saved)]);
        assert_eq!(m.layout(), saved);
    });
}

#[test]
fn without_a_renderer_a_reset_takes_the_demonstrations_own_defaults() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let defaults = m.shot().clone();
        parts.send(&mut m, Change::SetCamera(a_camera())).unwrap();
        assert_ne!(m.shot().camera, defaults.camera);
        parts.send(&mut m, Change::Reset).unwrap();
        assert_eq!(*m.shot(), defaults);
    });
}
