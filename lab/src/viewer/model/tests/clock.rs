//! Time through `update` without a GPU: the clock controller's messages, playback's effects (the narration, the
//! skip notice), the intro's glide, and what a change reports it moved for the agents' animations.

use super::follow_ups::timeline;
use super::{Parts, a_camera, model, with_test};
use crate::animation::Intro;
use crate::camera::FreeCamera;
use crate::viewer::Viewer;
use crate::viewer::control::clock::ClockController;
use crate::viewer::effect::Effect;
use crate::viewer::model::{Model, Opening, TimelineFacts};
use crate::viewer::msg::{Change, Changed, Moved, Msg, Source};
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
            features: Default::default(),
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
        let created = Instant::now();
        let loaded = created + Duration::from_secs(30);
        let mut clock = ClockController::new(created, 0);
        clock.start(loaded, 0);
        let advance = |parts: &mut Parts, m: &mut Model, t: f32| {
            let now = loaded + Duration::from_secs_f32(t);
            let messages = clock.messages(m, 30.0, now, 0.0);
            assert_eq!(messages.len(), 2);
            assert!(matches!(messages[0].change, Change::Advance { .. }));
            assert!(matches!(messages[1].change, Change::IntroStep { t: elapsed } if elapsed == t));
            for msg in messages {
                assert_eq!(msg.source, Source::Clock);
                parts.outcome(m, msg.source, msg.change).unwrap();
            }
        };
        advance(&mut parts, &mut m, 1.0);
        assert_eq!(m.intro_camera(), Some(motion.camera(shot.camera, 1.0)));
        parts.send(&mut m, Change::EndIntro).unwrap();
        assert_eq!(m.intro(), None);
        assert_eq!(m.shot().camera, motion.camera(shot.camera, 1.0));
        // At its end, the glide is over and the shot's camera is untouched.
        let mut m = Model::new(opening(Some(motion)), 1);
        advance(&mut parts, &mut m, Intro::SECONDS);
        let later = loaded + Duration::from_secs(60);
        assert_eq!(clock.messages(&m, 30.0, later, 0.0).len(), 1);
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

impl Viewer {
    /// The real message and effect runners, with a test timeline and no window, renderer or audio process.
    pub(crate) fn for_clock_test() -> Self {
        let options = crate::viewer::ViewerOptions {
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
        };
        Self::with_timeline(options, Some(timeline()), |_| None, Default::default).unwrap()
    }
}

#[test]
fn starting_audio_holds_the_frame_for_a_tenth_of_a_second() {
    let now = Instant::now();
    let mut clock = ClockController::new(now, 0);
    let at = |clock: &ClockController, ms| {
        clock.anchored_frame(1000.0, 1.0, now + Duration::from_millis(ms))
    };
    clock.anchor_audio(true, 40, now);
    assert_eq!(at(&clock, 100), 40);
    assert_eq!(at(&clock, 101), 41);
    clock.anchor_audio(false, 40, now);
    assert_eq!(at(&clock, 1), 41);
}

#[test]
fn the_viewer_restarts_at_the_current_frame_and_records_who_moved() {
    with_test(|| {
        let mut app = Viewer::for_clock_test();
        app.apply(Change::PlayTimeline { from: Some(2.0) });
        assert!(app.take_moved().playback_started);
        app.audio = Some(crate::audio::AudioPlayer::recording());
        app.clock.hold(0);
        let volume = crate::volume::Volume::new(50);
        let before = Instant::now();
        let outcome = app
            .send(Msg::user(Change::SetNarration(volume, true)))
            .unwrap();
        assert_eq!(
            outcome.effects,
            [
                Effect::SetGain(volume.gain()),
                Effect::RestartAudio {
                    frame: 60,
                    speed: 1.0
                },
            ]
        );
        assert_eq!(
            app.audio.as_ref().unwrap().starts.as_deref(),
            Some([(2.0, volume.gain())].as_slice())
        );
        assert_eq!(app.anchored_frame(before + Duration::from_millis(100)), 60);
        app.apply(Change::PauseTimeline);
        app.apply(Change::PlaceMainCamera(a_camera()));
        let mut shot = app.model.shot().clone();
        shot.camera.yaw += 1.0;
        app.send(Msg::new(
            Source::Feature(""),
            Change::ReplaceShot(Box::new(shot)),
        ))
        .unwrap();
        app.apply_scripted(Change::PlaceFreeCamera(FreeCamera::default()));
        assert_eq!(
            app.take_moved(),
            Moved {
                main: vec![Source::User, Source::Feature("")],
                free: vec![Source::Script],
                playback_started: false,
            }
        );
        assert_eq!(app.take_moved(), Moved::default());
    });
}
