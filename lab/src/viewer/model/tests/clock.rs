//! Time through `update` without a GPU: the clock controller's messages, playback's effects (the narration, the
//! skip notice), the intro's glide, and what a change reports it moved for the agents' animations.

use super::follow_ups::timeline;
use super::{Parts, a_camera, model, with_test};
use crate::animation::Intro;
use crate::camera::FreeCamera;
use crate::viewer::control::clock::ClockController;
use crate::viewer::effect::Effect;
use crate::viewer::model::{Model, Opening, TimelineFacts};
use crate::viewer::msg::{Change, Changed, Source};
use std::time::{Duration, Instant};

/// Parts with the test timeline loaded, and a model of it in timeline mode at `frame`, playing or paused.
fn on_timeline(frame: u64, playing: bool) -> (Parts, Model) {
    let mut parts = Parts::new();
    let t = timeline();
    let mut m = model(Some(TimelineFacts::of(&t)));
    parts.timeline = Some(t);
    let cursor = Change::SetTimelineCursor {
        frame,
        mode: true,
        playing,
    };
    parts.send(&mut m, cursor).expect("the cursor is set");
    (parts, m)
}

#[test]
fn frame_by_frame_the_clock_moves_one_frame_a_tick_and_stops_at_the_end() {
    with_test(|| {
        let (mut parts, mut m) = on_timeline(295, true);
        let mut clock = ClockController::new(Instant::now(), 0);
        clock.set_frame_by_frame(true);
        for tick in 0..10 {
            for msg in clock.messages(&m, 30.0, Instant::now(), 1.0 / 60.0) {
                assert_eq!(msg.source, Source::Clock);
                let _ = parts.outcome(&mut m, msg.source, msg.change);
            }
            // One frame a tick, until the last.
            assert_eq!(m.timeline_frame(), (296 + tick).min(299));
        }
        assert_eq!(m.timeline_frame(), 299);
        assert!(!m.playing() && m.timeline_mode());
    });
}

#[test]
fn a_fixed_step_is_the_frames_step() {
    let start = Instant::now();
    let mut clock = ClockController::new(start, 0);
    clock.set_fixed_dt(Some(0.25));
    assert_eq!(clock.frame(start + Duration::from_millis(5)), 0.25);
    clock.set_fixed_dt(None);
    // Without it, the wall clock's step, at most a tenth of a second.
    assert_eq!(clock.frame(start + Duration::from_secs(5)), 0.1);
    assert_eq!(clock.frame_times().count(), 2);
}

#[test]
fn skips_in_a_row_add_up_in_the_notice() {
    let start = Instant::now();
    let mut clock = ClockController::new(start, 0);
    clock.skipped(10, start);
    clock.skipped(10, start + Duration::from_millis(100));
    assert_eq!(
        clock
            .skip_notice(start + Duration::from_millis(100))
            .map(|n| n.0),
        Some(20)
    );
    // The other way starts over; the notice is gone once its time is up.
    clock.skipped(-10, start + Duration::from_millis(200));
    assert_eq!(
        clock
            .skip_notice(start + Duration::from_millis(200))
            .map(|n| n.0),
        Some(-10)
    );
    assert_eq!(clock.skip_notice(start + Duration::from_secs(5)), None);
}

#[test]
fn a_skip_seeks_its_seconds_and_asks_for_the_notice() {
    with_test(|| {
        let (mut parts, mut m) = on_timeline(0, false);
        let outcome = parts
            .outcome(&mut m, Source::User, Change::Skip(5))
            .unwrap();
        assert_eq!(m.timeline_frame(), 150);
        assert_eq!(outcome.effects, [Effect::Skipped(5)]);
    });
}

#[test]
fn a_seek_while_playing_restarts_the_narration_there() {
    with_test(|| {
        let (mut parts, mut m) = on_timeline(10, true);
        let outcome = parts
            .outcome(&mut m, Source::User, Change::Seek(0.5))
            .unwrap();
        assert_eq!(m.timeline_frame(), 150);
        assert_eq!(
            outcome.effects,
            [Effect::RestartAudio {
                frame: 150,
                speed: 1.0
            }]
        );
    });
}

#[test]
fn a_change_of_speed_while_playing_goes_on_from_the_clocks_frame() {
    with_test(|| {
        let (mut parts, mut m) = on_timeline(10, true);
        parts.timeline_now = 100;
        let outcome = parts
            .outcome(&mut m, Source::User, Change::SetSpeed(2.0))
            .unwrap();
        assert_eq!((m.timeline_frame(), m.speed()), (100, 2.0));
        assert_eq!(
            outcome.effects,
            [Effect::RestartAudio {
                frame: 100,
                speed: 2.0
            }]
        );
    });
}

#[test]
fn the_intro_glides_by_the_clock_and_cut_keeps_its_camera() {
    with_test(|| {
        let mut parts = Parts::new();
        let shot = model(None).shot().clone();
        let motion = Intro::Swing.fit(shot.camera, |_| true);
        let opening = |intro| Opening {
            shot: shot.clone(),
            timeline: None,
            timeline_frame: 0,
            timeline_mode: false,
            narration: crate::volume::Volume::new(100),
            tab: Default::default(),
            layout: Default::default(),
            intro,
        };
        let mut m = Model::new(opening(Some(motion)), 1);
        parts.send(&mut m, Change::IntroStep { t: 1.0 }).unwrap();
        assert_eq!(m.intro_camera(), Some(motion.camera(shot.camera, 1.0)));
        parts.send(&mut m, Change::EndIntro).unwrap();
        assert_eq!(m.intro(), None);
        assert_eq!(m.shot().camera, motion.camera(shot.camera, 1.0));
        // At its end, the glide is over and the shot's camera is untouched.
        let mut m = Model::new(opening(Some(motion)), 1);
        parts
            .send(&mut m, Change::IntroStep { t: Intro::SECONDS })
            .unwrap();
        assert_eq!(m.intro(), None);
        assert_eq!(m.shot().camera, shot.camera);
    });
}

#[test]
fn a_change_reports_the_cameras_it_moved() {
    with_test(|| {
        let mut parts = Parts::new();
        let mut m = model(None);
        let moved = |parts: &mut Parts, m: &mut Model, change| {
            parts.outcome(m, Source::User, change).unwrap().changed
        };
        let main = moved(&mut parts, &mut m, Change::PlaceMainCamera(a_camera()));
        assert_eq!(
            main,
            Changed {
                main_camera: true,
                ..Changed::default()
            }
        );
        let free = moved(
            &mut parts,
            &mut m,
            Change::PlaceFreeCamera(FreeCamera::default()),
        );
        assert!(free.free_camera && !free.main_camera);
        // The same place again moves nothing.
        let again = moved(
            &mut parts,
            &mut m,
            Change::PlaceFreeCamera(FreeCamera::default()),
        );
        assert_eq!(again, Changed::default());
    });
}

#[test]
fn entering_the_timeline_is_not_a_move_and_playing_it_is_reported() {
    with_test(|| {
        let mut parts = Parts::new();
        let t = timeline();
        let mut m = model(Some(TimelineFacts::of(&t)));
        parts.timeline = Some(t);
        let place = Change::PlaceFreeCamera(FreeCamera::default());
        parts.outcome(&mut m, Source::User, place).unwrap();
        // The change of mode gives the free camera back to the shot: not a move of it.
        let toggled = parts
            .outcome(&mut m, Source::User, Change::ToggleTimeline)
            .unwrap();
        assert_eq!(m.free_view(), None);
        assert!(!toggled.changed.free_camera);
        let played = parts
            .outcome(&mut m, Source::User, Change::PlayTimeline { from: None })
            .unwrap();
        assert!(played.changed.playback_started);
    });
}
