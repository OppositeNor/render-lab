//! `update`'s rules without a GPU: the test investigation current, no renderer, no audio, no loaded timeline unless a
//! test loads one.

use super::*;
use crate::camera::OrbitCamera;
use crate::viewer::msg::{Change, Msg, Refusal, Source};
use crate::viewer::{ViewerExit, ViewerOptions};

mod clock;
mod follow_ups;

/// The parts of the viewer `update` reaches besides the model, owned by the test.
struct Parts {
    /// The loaded timeline, if any (its clock in the model's `TimelineFacts`).
    timeline: Option<crate::shot::Timeline>,
    /// The frame the playing timeline's clock reads now.
    timeline_now: u64,
    exit: ViewerExit,
    leaving: bool,
    popups: crate::popup::Popups,
    options: ViewerOptions,
    features: crate::feature::Features,
}

impl Parts {
    fn new() -> Parts {
        Parts {
            timeline: None,
            timeline_now: 0,
            exit: ViewerExit::Closed,
            leaving: false,
            popups: Default::default(),
            options: ViewerOptions {
                timeline: None,
                audio: None,
                manifest_dir: Default::default(),
                ui_scale: 1.0,
                autotest: None,
                width: 320,
                height: 180,
                locale: None,
                start_frame: 0,
                fullscreen: false,
                narration: crate::volume::Volume::new(100),
                tab: None,
                demo: None,
                layout: Default::default(),
                settings: None,
            },
            // No feature: none holds unsaved work, none adds a view.
            features: crate::feature::Features::default(),
        }
    }

    fn cx(&mut self) -> UpdateCtx<'_> {
        UpdateCtx {
            timeline: self.timeline.as_ref(),
            renderer: None,
            inspecting: None,
            timeline_now: self.timeline_now,
            exit: &mut self.exit,
            leaving: &mut self.leaving,
            popups: &mut self.popups,
            options: &self.options,
            features: &self.features,
        }
    }

    fn send(&mut self, model: &mut Model, change: Change) -> Result<(), Refusal> {
        self.outcome(model, Source::Script, change).map(|_| ())
    }

    /// `change` from `source` through `update`: what it did besides the model.
    fn outcome(
        &mut self,
        model: &mut Model,
        source: Source,
        change: Change,
    ) -> Result<crate::viewer::msg::Outcome, Refusal> {
        update(model, &mut self.cx(), Msg::new(source, change))
    }

    fn check(&mut self, model: &Model, change: &Change) -> Result<(), Refusal> {
        update::check(model, &self.cx(), change)
    }
}

/// A model of the test investigation's first demonstration; `facts`: a timeline is loaded, with that clock.
fn model(facts: Option<TimelineFacts>) -> Model {
    let demo = crate::investigation::current().demos()[0];
    Model::new(
        Opening {
            shot: ShotState::for_demo(demo),
            timeline: facts,
            timeline_frame: 0,
            timeline_mode: false,
            narration: crate::volume::Volume::new(100),
            tab: DockTab::default(),
            layout: Default::default(),
            intro: None,
        },
        1,
    )
}

/// A model whose timeline (only its clock: no shot to draw) plays.
fn playing() -> Model {
    let mut m = model(Some(TimelineFacts {
        fps: 30,
        total_frames: 300,
    }));
    let cursor = Change::SetTimelineCursor {
        frame: 10,
        mode: true,
        playing: true,
    };
    Parts::new()
        .send(&mut m, cursor)
        .expect("the cursor is set");
    assert!(m.timeline_playing());
    m
}

fn with_test(f: impl FnOnce()) {
    crate::investigation::scoped(crate::values::tests::test_investigation(), f)
}

fn set_param() -> Change {
    Change::SetParam("exposure", 2.0)
}

fn a_camera() -> OrbitCamera {
    OrbitCamera {
        yaw: 33.0,
        ..OrbitCamera::default()
    }
}

#[test]
fn a_playing_timeline_refuses_a_value_and_changes_nothing() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let before = m.clone();
        assert_eq!(
            parts.send(&mut m, set_param()),
            Err(Refusal::Playing { what: "the values" })
        );
        assert_eq!(m, before);
    });
}

#[test]
fn a_playing_timeline_refuses_the_main_camera_not_the_free_one() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let before = m.clone();
        let camera = Change::SetCamera(a_camera());
        assert_eq!(
            parts.send(&mut m, camera.clone()),
            Err(Refusal::Playing {
                what: "the main camera"
            })
        );
        assert_eq!(m, before);
        // The free camera on and its view focused: the camera sliders move it, playing or not.
        let mut free = m.shot().free_camera;
        free.on = true;
        parts.send(&mut m, Change::PlaceFreeCamera(free)).unwrap();
        parts.send(&mut m, Change::SetFocus(ViewId::FREE)).unwrap();
        parts.send(&mut m, camera).expect("the free camera moves");
        assert_eq!(m.free_view().map(|f| f.orbit().yaw), Some(33.0));
        assert_eq!(m.shot().camera, before.shot().camera);
    });
}

#[test]
fn without_a_timeline_toggling_it_is_ignored() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let before = m.clone();
        let toggle = Change::ToggleTimeline;
        assert_eq!(parts.send(&mut m, toggle), Err(Refusal::Ignored));
        assert_eq!(m, before);
        assert_eq!(
            parts.send(&mut m, Change::PlayTimeline { from: None }),
            Err(Refusal::NoTimeline)
        );
        assert_eq!(m, before);
    });
}

#[test]
fn home_leaves_when_nothing_is_unsaved() {
    // A feature holding unsaved work (which holds Home for the user's answer) cannot be put in the test
    // investigation's features, so only the plain case is tested.
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        parts.send(&mut m, Change::Home).unwrap();
        assert_eq!((parts.exit, parts.leaving), (ViewerExit::Back, true));
        assert_eq!(m.confirm(), None);
    });
}

#[test]
fn placing_the_main_camera_focuses_the_main_view() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        parts.send(&mut m, Change::SetFocus(ViewId::FREE)).unwrap();
        parts
            .send(&mut m, Change::PlaceMainCamera(a_camera()))
            .unwrap();
        assert_eq!(m.focus(), ViewId::MAIN);
        assert_eq!(m.shot().camera, a_camera());
    });
}

#[test]
fn check_refuses_what_update_refuses() {
    with_test(|| {
        let mut parts = Parts::new();
        let cases = [
            (playing(), set_param()),
            (playing(), Change::SetCamera(a_camera())),
            (model(None), Change::ToggleTimeline),
            (model(None), set_param()),
        ];
        for (mut m, change) in cases {
            let checked = parts.check(&m, &change);
            assert_eq!(checked, parts.send(&mut m, change));
        }
    });
}

#[test]
fn a_playing_timeline_refuses_the_pointers_main_camera_not_the_free_one() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let before = m.clone();
        let camera = a_camera();
        let main = Change::MoveCamera {
            target: crate::viewer::CameraTarget::Main,
            camera,
        };
        assert_eq!(
            parts.send(&mut m, main),
            Err(Refusal::Playing {
                what: "the main camera"
            })
        );
        assert_eq!(m, before);
        let free = Change::MoveCamera {
            target: crate::viewer::CameraTarget::Free,
            camera,
        };
        parts.send(&mut m, free).expect("the free camera moves");
        assert_eq!(m.free_view().map(|f| f.orbit().yaw), Some(33.0));
        assert_eq!(m.shot().camera, before.shot().camera);
    });
}

#[test]
fn the_playback_rule_holds_each_edit_only_while_the_timeline_plays() {
    use crate::viewer::{Edit, refuse_while_playing};
    with_test(|| {
        let edits = [
            Edit::Values,
            Edit::MainCamera,
            Edit::PanelOrInspect,
            Edit::Highlight,
        ];
        let paused = {
            let mut m = playing();
            Parts::new().send(&mut m, Change::PauseTimeline).unwrap();
            m
        };
        for edit in edits {
            let what = edit.what();
            assert_eq!(
                refuse_while_playing(&playing(), edit),
                Err(Refusal::Playing { what })
            );
            assert_eq!(refuse_while_playing(&paused, edit), Ok(()));
            assert_eq!(refuse_while_playing(&model(None), edit), Ok(()));
        }
    });
}

#[test]
fn a_playing_timeline_takes_the_free_camera_alone_and_refuses_both_with_the_main() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let before = m.clone();
        let mut free = m.shot().free_camera;
        free.on = true;
        let both = Change::SetCameras {
            main: Some(a_camera()),
            free: Some(free),
        };
        assert_eq!(
            parts.send(&mut m, both),
            Err(Refusal::Playing {
                what: "the main camera"
            })
        );
        assert_eq!(m, before);
        assert_eq!(before.free_view(), None);
        let alone = Change::SetCameras {
            main: None,
            free: Some(free),
        };
        parts
            .send(&mut m, alone)
            .expect("the free camera is placed");
        assert_eq!(m.free_view(), Some(free));
        assert_eq!(m.shot().camera, before.shot().camera);
    });
}

#[test]
fn a_playing_timeline_opens_a_tab_but_refuses_the_panel_and_the_inspector() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let code = DockTab("code");
        assert_ne!(m.tab(), code);
        let tab = Change::SelectTab(code);
        parts.send(&mut m, tab).expect("a tab opens while it plays");
        assert_eq!(m.tab(), code);
        let what = "the panel and the inspector";
        let before = m.clone();
        let panel = Change::SetPanel(crate::shot::PanelMode::ALL[0]);
        assert_eq!(parts.send(&mut m, panel), Err(Refusal::Playing { what }));
        let inspect = Change::Inspect(Some("a.b".into()));
        assert_eq!(parts.send(&mut m, inspect), Err(Refusal::Playing { what }));
        assert_eq!(m, before);
    });
}

#[test]
fn without_a_timeline_pausing_is_refused() {
    with_test(|| {
        let mut m = model(None);
        let before = m.clone();
        assert_eq!(
            Parts::new().send(&mut m, Change::PauseTimeline),
            Err(Refusal::NoTimeline)
        );
        assert_eq!(m, before);
    });
}

#[test]
fn a_playing_timeline_refuses_values_set_and_changes_nothing() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = playing();
        let before = m.clone();
        let values = Change::SetValues(vec![("exposure".into(), 2.0)]);
        assert_eq!(
            parts.send(&mut m, values.clone()),
            Err(Refusal::Playing { what: "the values" })
        );
        assert_eq!(m, before);
        // Without a timeline the values are set.
        let mut paused = model(None);
        assert_ne!(
            paused.shot().try_get("exposure").map(|v| v.f32()),
            Some(2.0)
        );
        parts
            .send(&mut paused, values)
            .expect("set without a timeline");
        assert_eq!(
            paused.shot().try_get("exposure").map(|v| v.f32()),
            Some(2.0)
        );
    });
}
