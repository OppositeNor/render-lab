//! The input controller without a GPU: the test investigation current, no renderer, one main view of 100 by
//! 100 points at scale 1.

use super::*;
use crate::shot::ShotState;
use crate::viewer::model::{Model, Opening};

fn with_test(f: impl FnOnce()) {
    crate::investigation::scoped(crate::values::tests::test_investigation(), f)
}

/// A model of the test investigation's first demonstration, no timeline.
fn model() -> Model {
    let demo = crate::investigation::current().demos()[0];
    Model::new(
        Opening {
            features: Default::default(),
            shot: ShotState::for_demo(demo),
            timeline: None,
            timeline_frame: 0,
            timeline_mode: false,
            narration: crate::volume::Volume::new(100),
            tab: Default::default(),
            layout: Default::default(),
            intro: None,
        },
        1,
    )
}

const VIEWS: [(ViewId, egui::Rect); 1] = [(
    ViewId::MAIN,
    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(100.0, 100.0)),
)];

/// The viewer as input reads it: `model`, the main view under the whole canvas, the pointer over the views or,
/// with `ui`, over the chrome.
fn view(model: &Model, ui: bool) -> InputView<'_> {
    InputView {
        model,
        timeline: None,
        renderer: None,
        last_content: None,
        views: &VIEWS,
        overs: &[],
        last_insets: &[],
        scale: 1.0,
        viewport_height: 100.0,
        ui_has_pointer: ui,
        covered: false,
        intro_camera: None,
    }
}

fn press(input: &mut InputController, v: &InputView, button: MouseButton, at: Vec2) -> InputOut {
    let moved = input.cursor_moved(at, v);
    assert!(moved.msgs.is_empty() && moved.intents.is_empty());
    input.mouse_button(button, true, v)
}

/// The gestures of messages that move the main camera, and how many other messages there were.
fn main_moves(out: &[InputOut]) -> (Vec<Option<GestureId>>, usize) {
    let msgs = out.iter().flat_map(|o| &o.msgs);
    let (moves, other): (Vec<&Msg>, Vec<&Msg>) = msgs.partition(|m| {
        matches!(
            m.change,
            Change::MoveCamera {
                target: CameraTarget::Main,
                ..
            }
        )
    });
    (moves.iter().map(|m| m.gesture).collect(), other.len())
}

#[test]
fn a_drag_over_the_main_view_moves_its_camera_as_one_gesture() {
    with_test(|| {
        let m = model();
        let v = view(&m, false);
        let mut input = InputController::default();
        let mut out = vec![press(
            &mut input,
            &v,
            MouseButton::Left,
            Vec2::new(50.0, 50.0),
        )];
        for k in 1..=3 {
            out.push(input.cursor_moved(Vec2::new(50.0 + 10.0 * k as f32, 50.0), &v));
        }
        out.push(input.mouse_button(MouseButton::Left, false, &v));
        let (gestures, other) = main_moves(&out);
        assert_eq!(gestures.len(), 3);
        assert_eq!(other, 0, "a drag is no click: no focus, no pick");
        assert!(out.iter().all(|o| o.intents.is_empty()));
        assert!(gestures[0].is_some() && gestures.iter().all(|g| *g == gestures[0]));
        // The release closed the gesture: the next drag is another one.
        press(&mut input, &v, MouseButton::Left, Vec2::new(50.0, 50.0));
        let next = input.cursor_moved(Vec2::new(70.0, 50.0), &v);
        let (next, _) = main_moves(&[next]);
        assert!(next[0].is_some() && next[0] != gestures[0]);
    });
}

#[test]
fn the_fly_camera_moves_while_the_right_button_is_held() {
    with_test(|| {
        let m = model();
        let v = view(&m, false);
        let mut input = InputController::default();
        input.key_state(crate::bindings::FLY_FORWARD, true);
        assert!(input.fly(0.1, &v).msgs.is_empty(), "no drag: no flight");
        press(&mut input, &v, crate::bindings::FLY, Vec2::new(50.0, 50.0));
        let out = [input.fly(0.1, &v), input.fly(0.1, &v)];
        let (gestures, other) = main_moves(&out);
        assert_eq!((gestures.len(), other), (2, 0));
        assert!(gestures[0].is_some() && gestures[0] == gestures[1]);
        input.mouse_button(crate::bindings::FLY, false, &v);
        assert!(input.fly(0.1, &v).msgs.is_empty(), "released: no flight");
    });
}

#[test]
fn a_press_over_the_chrome_is_the_chromes() {
    with_test(|| {
        let m = model();
        let v = view(&m, true);
        let mut input = InputController::default();
        let out = [
            press(&mut input, &v, MouseButton::Left, Vec2::new(50.0, 50.0)),
            input.cursor_moved(Vec2::new(80.0, 50.0), &v),
            input.mouse_button(MouseButton::Left, false, &v),
        ];
        assert!(
            out.iter()
                .all(|o| o.msgs.is_empty() && o.intents.is_empty())
        );
    });
}

#[test]
fn the_wheel_while_flying_sets_the_speed_within_its_range() {
    with_test(|| {
        let m = model();
        let v = view(&m, false);
        let mut input = InputController::default();
        press(&mut input, &v, crate::bindings::FLY, Vec2::new(50.0, 50.0));
        let speed = input.fly_speed();
        assert!(input.wheel(1.0, &v).msgs.is_empty());
        assert!(input.fly_speed() > speed);
        for _ in 0..100 {
            input.wheel(5.0, &v);
        }
        assert_eq!(input.fly_speed(), FLY_SPEED_MAX);
        for _ in 0..100 {
            input.wheel(-5.0, &v);
        }
        assert_eq!(input.fly_speed(), FLY_SPEED_MIN);
    });
}

#[test]
fn f1_toggles_the_help_and_esc_uncovers_what_covers_the_viewer() {
    // Esc's close comes after the demonstration keys, which read demonstrations the test investigation lacks:
    // over a feature's full-screen view, Esc is the feature's.
    with_test(|| {
        let m = model();
        let mut v = view(&m, false);
        v.covered = true;
        let input = InputController::default();
        let help = input.key(crate::bindings::HELP, &v);
        assert_eq!(help.msgs.len(), 1);
        assert_eq!(help.msgs[0].change, Change::ToggleHelp);
        assert_eq!(help.msgs[0].gesture, None);
        let back = input.key(crate::bindings::BACK, &v);
        assert!(back.msgs.is_empty());
        assert_eq!(back.intents, vec![Intent::Uncover]);
    });
}
