//! Animations an agent starts (`values.animate`, `camera.animate`): values and cameras moved from where they
//! are to where it asks over some seconds of the wall clock, a step on each poll of the hub (`Lab::tick`). A
//! whole number, a flag, or a choice jumps at the end; a yaw turns the short way round. A camera another source
//! moves (the user's drag, another agent's `camera.set`) is let go: the viewer says who moved what (`Moved`).

use crate::camera::{FreeCamera, OrbitCamera};
use crate::viewer::Viewer;
use crate::viewer::{Moved, Source};
use std::time::Instant;

/// How an animation moves between its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    /// Slow at both ends (smoothstep).
    Smooth,
}

impl Easing {
    pub fn parse(name: &str) -> Option<Easing> {
        match name {
            "linear" => Some(Easing::Linear),
            "smooth" => Some(Easing::Smooth),
            _ => None,
        }
    }

    /// The share of the way at `t`, the share of the time (both 0 to 1).
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Easing::Linear => t,
            Easing::Smooth => t * t * (3.0 - 2.0 * t),
        }
    }
}

/// `t` of the way from `a` to `b`, in f64 so that finite ends (near f32's limit too) give a finite value; the ends
/// themselves at 0 and 1.
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    match t {
        t if t <= 0.0 => a,
        t if t >= 1.0 => b,
        t => {
            let (a, b) = (f64::from(a), f64::from(b));
            (a + (b - a) * f64::from(t)) as f32
        }
    }
}

/// A yaw in degrees between `a` and `b`, the short way round, kept in -180..180.
pub fn lerp_yaw(a: f32, b: f32, t: f32) -> f32 {
    let turn = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    (a + turn * t + 540.0).rem_euclid(360.0) - 180.0
}

/// What a camera animation moves: the fields both cameras share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub target: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov: f32,
}

impl Pose {
    pub fn of_main(camera: &OrbitCamera) -> Pose {
        Pose {
            target: camera.target,
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
            fov: camera.fov,
        }
    }

    pub fn of_free(camera: &FreeCamera) -> Pose {
        Pose {
            target: camera.target,
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
            fov: camera.fov,
        }
    }

    /// `t` of the way from `self` to `to`.
    pub fn toward(&self, to: &Pose, t: f32) -> Pose {
        Pose {
            target: std::array::from_fn(|i| lerp(self.target[i], to.target[i], t)),
            yaw: lerp_yaw(self.yaw, to.yaw, t),
            pitch: lerp(self.pitch, to.pitch, t),
            distance: lerp(self.distance, to.distance, t),
            fov: lerp(self.fov, to.fov, t),
        }
    }

    fn onto_main(&self, mut camera: OrbitCamera) -> OrbitCamera {
        camera.target = self.target;
        camera.yaw = self.yaw;
        camera.pitch = self.pitch;
        camera.distance = self.distance;
        camera.fov = self.fov;
        camera
    }

    fn onto_free(&self, mut camera: FreeCamera) -> FreeCamera {
        camera.target = self.target;
        camera.yaw = self.yaw;
        camera.pitch = self.pitch;
        camera.distance = self.distance;
        camera.fov = self.fov;
        camera
    }
}

/// One value channel's move: its key, its ends, and whether it jumps at the end instead.
pub struct Channel {
    pub key: String,
    pub from: f32,
    pub to: f32,
    pub snaps: bool,
}

impl Channel {
    pub fn at(&self, t: f32) -> f32 {
        match (self.snaps, t >= 1.0) {
            (true, true) => self.to,
            (true, false) => self.from,
            (false, _) => lerp(self.from, self.to, t),
        }
    }
}

/// What an animation moves.
pub enum Track {
    Values(Vec<Channel>),
    /// The main and/or free camera between their ends; a camera another source moves is let go (none).
    Camera {
        main: Option<(Pose, Pose)>,
        free: Option<(Pose, Pose)>,
    },
}

impl Track {
    /// Whether it still moves something.
    fn moves(&self) -> bool {
        match self {
            Track::Values(channels) => !channels.is_empty(),
            Track::Camera { main, free } => main.is_some() || free.is_some(),
        }
    }
}

/// One running animation.
pub struct Animation {
    pub id: u64,
    /// The investigation it was started on (`<package>/<path>`): another one's viewer ends it.
    pub investigation: String,
    /// The demonstration instance it was started on: the same demonstration opened again ends it, as another
    /// demonstration does.
    pub instance: u64,
    pub started: Instant,
    pub seconds: f32,
    pub easing: Easing,
    pub track: Track,
    /// Whether the timeline's playback took the main camera this track wanted.
    interrupted: bool,
}

/// The animations running, and how those a call waits for ended.
#[derive(Default)]
pub struct Animations {
    next: u64,
    running: Vec<Animation>,
    waited: std::collections::BTreeSet<u64>,
    ended: std::collections::BTreeMap<u64, &'static str>,
}

impl Animations {
    pub fn is_empty(&self) -> bool {
        self.running.is_empty()
    }

    /// A call waits for animation `id` to end (`outcome`).
    pub fn wait_for(&mut self, id: u64) {
        self.waited.insert(id);
    }

    /// How animation `id` ended, once it has: finished, cancelled, replaced, stopped (its demonstration or viewer
    /// changed), interrupted (the timeline's playback took its values or main camera), or moved (the user took its
    /// camera); once.
    pub fn outcome(&mut self, id: u64) -> Option<&'static str> {
        let how = self.ended.remove(&id)?;
        self.waited.remove(&id);
        Some(how)
    }

    /// No call waits for animation `id` any more.
    pub fn forget(&mut self, id: u64) {
        self.waited.remove(&id);
        self.ended.remove(&id);
    }

    /// Records how the animations `ended` ended, for the calls waiting for them.
    fn end(&mut self, ended: impl IntoIterator<Item = (u64, &'static str)>) {
        for (id, how) in ended {
            if self.waited.contains(&id) {
                self.ended.insert(id, how);
            }
        }
    }

    /// Starts an animation; its id. A camera animation replaces one of the same camera, a value animation the
    /// channels another one moves, on the same demonstration instance.
    pub fn start(
        &mut self,
        investigation: String,
        instance: u64,
        seconds: f32,
        easing: Easing,
        track: Track,
    ) -> u64 {
        self.next += 1;
        // A track this one takes the last of what it moved from was replaced; one already let go ends on its tick.
        let mut replaced = Vec::new();
        for running in &mut self.running {
            if running.investigation != investigation || running.instance != instance {
                continue;
            }
            let moved = running.track.moves();
            match (&mut running.track, &track) {
                (Track::Values(old), Track::Values(new)) => {
                    old.retain(|c| new.iter().all(|n| n.key != c.key));
                }
                (Track::Camera { main, free }, Track::Camera { main: m, free: f }) => {
                    if m.is_some() {
                        *main = None;
                    }
                    if f.is_some() {
                        *free = None;
                    }
                }
                _ => {}
            }
            if moved && !running.track.moves() {
                replaced.push((running.id, "replaced"));
            }
        }
        self.running
            .retain(|a| replaced.iter().all(|(id, _)| *id != a.id));
        self.running.push(Animation {
            id: self.next,
            investigation,
            instance,
            started: Instant::now(),
            seconds: seconds.max(0.0),
            easing,
            track,
            interrupted: false,
        });
        self.end(replaced);
        self.next
    }

    /// Stops animation `id` where it is; whether it was running.
    pub fn cancel(&mut self, id: u64) -> bool {
        let before = self.running.len();
        self.running.retain(|a| a.id != id);
        let cancelled = self.running.len() != before;
        if cancelled {
            self.end([(id, "cancelled")]);
        }
        cancelled
    }

    /// Stops every animation (the agents left, or the viewer went).
    pub fn clear(&mut self) {
        let stopped: Vec<_> = self.running.drain(..).map(|a| (a.id, "stopped")).collect();
        self.end(stopped);
    }

    /// The timeline's playback took the shot on `investigation` and demonstration `instance`: their value tracks end
    /// interrupted, and their camera tracks let go of their main camera (the playback owns it), ending if their free
    /// camera was all they had (one that let go of both before ends moved at its step). An animation of another
    /// investigation or demonstration ends stopped instead.
    pub fn playback_started(&mut self, investigation: &str, instance: u64) {
        let mut ended = Vec::new();
        self.running.retain_mut(|animation| {
            if animation.investigation != investigation || animation.instance != instance {
                ended.push((animation.id, "stopped"));
                return false;
            }
            match &mut animation.track {
                Track::Values(_) => {
                    ended.push((animation.id, "interrupted"));
                    false
                }
                Track::Camera { main, free, .. } => {
                    // Let go of both cameras already, it ends moved at its next step.
                    if main.is_none() && free.is_none() {
                        return true;
                    }
                    if main.is_some() {
                        *main = None;
                        animation.interrupted = true;
                    }
                    if free.is_none() {
                        ended.push((animation.id, "interrupted"));
                        return false;
                    }
                    true
                }
            }
        });
        self.end(ended);
    }

    /// What the viewer says moved since it was last asked (`Viewer::take_moved`), on `investigation`'s demonstration
    /// `instance`: playback started first (it takes the values and the main camera, as `playback_started`), then
    /// every camera track lets go of a camera another source moved. Read before a start, so that moves made
    /// before it do not end the new track.
    pub fn observe(&mut self, moved: &Moved, investigation: &str, instance: u64) {
        if moved.playback_started {
            self.playback_started(investigation, instance);
        }
        self.let_go(moved);
    }

    /// Each camera track lets go of a camera a source other than itself moved.
    fn let_go(&mut self, moved: &Moved) {
        for animation in &mut self.running {
            let own = Source::Animation(animation.id);
            if let Track::Camera { main, free } = &mut animation.track {
                if moved.main.iter().any(|source| *source != own) {
                    *main = None;
                }
                if moved.free.iter().any(|source| *source != own) {
                    *free = None;
                }
            }
        }
    }

    /// Moves each animation of `investigation` and demonstration `instance` to where it is at `now` on `app`;
    /// the others, and the finished, end. What moved since the last tick is observed first, and what each
    /// animation's steps moved before the next one steps (a later track lets go of a camera an earlier one moved).
    pub fn tick(&mut self, app: &mut Viewer, investigation: &str, instance: u64, now: Instant) {
        self.observe(&app.take_moved(), investigation, instance);
        let mut ended = Vec::new();
        let mut index = 0;
        while index < self.running.len() {
            let animation = &mut self.running[index];
            let id = animation.id;
            let how = if animation.investigation != investigation || animation.instance != instance
            {
                Some("stopped")
            } else {
                animation.step(app, now)
            };
            self.let_go(&app.take_moved());
            match how {
                Some(how) => {
                    self.running.remove(index);
                    ended.push((id, how));
                }
                None => index += 1,
            }
        }
        self.end(ended);
    }
}

impl Animation {
    /// Moves this animation to where it is at `now` on `app`: how it ended, if it has (finished, or moved: the
    /// cameras it moved were all let go; interrupted, when the playback took its main camera).
    fn step(&mut self, app: &mut Viewer, now: Instant) -> Option<&'static str> {
        let elapsed = now.saturating_duration_since(self.started).as_secs_f32();
        let t = if self.seconds > 0.0 {
            (elapsed / self.seconds).min(1.0)
        } else {
            1.0
        };
        let eased = self.easing.at(t);
        let source = Source::Animation(self.id);
        let ended = if self.interrupted {
            "interrupted"
        } else {
            "finished"
        };
        match &mut self.track {
            Track::Values(channels) => {
                for channel in channels.iter() {
                    let value = if t >= 1.0 {
                        channel.at(1.0)
                    } else {
                        channel.at(eased)
                    };
                    app.set_value(source.clone(), &channel.key, value);
                }
            }
            Track::Camera { main, free } => {
                // Both cameras let go (moved by another source, or the main one taken by the playback): it ends.
                if main.is_none() && free.is_none() {
                    return Some(if self.interrupted {
                        "interrupted"
                    } else {
                        "moved"
                    });
                }
                if let Some((from, to)) = main {
                    let camera = from.toward(to, eased).onto_main(app.model().shot().camera);
                    app.place_camera(source.clone(), camera);
                }
                if let Some((from, to)) = free {
                    let shown = app.free_camera_shown();
                    app.place_free_camera(source, from.toward(to, eased).onto_free(shown));
                }
            }
        }
        (t >= 1.0).then_some(ended)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_runs_from_start_to_end() {
        for easing in [Easing::Linear, Easing::Smooth] {
            assert_eq!(easing.at(0.0), 0.0);
            assert_eq!(easing.at(1.0), 1.0);
            assert_eq!(easing.at(2.0), 1.0);
        }
        assert_eq!(Easing::Linear.at(0.25), 0.25);
        assert!(Easing::Smooth.at(0.25) < 0.25 && Easing::Smooth.at(0.75) > 0.75);
        assert_eq!(Easing::parse("smooth"), Some(Easing::Smooth));
        assert_eq!(Easing::parse("bounce"), None);
    }

    #[test]
    fn a_yaw_turns_the_short_way() {
        assert!((lerp_yaw(170.0, -170.0, 0.5).abs() - 180.0).abs() < 1e-4);
        assert!((lerp_yaw(-170.0, 170.0, 0.25) - (-175.0)).abs() < 1e-4);
        assert!((lerp_yaw(10.0, 50.0, 0.5) - 30.0).abs() < 1e-4);
        assert!((lerp_yaw(10.0, 50.0, 1.0) - 50.0).abs() < 1e-4);
    }

    #[test]
    fn a_whole_number_or_choice_jumps_at_the_end() {
        let channel = Channel {
            key: "k".into(),
            from: 1.0,
            to: 3.0,
            snaps: true,
        };
        assert_eq!(channel.at(0.0), 1.0);
        assert_eq!(channel.at(0.99), 1.0);
        assert_eq!(channel.at(1.0), 3.0);
        let smooth = Channel {
            snaps: false,
            ..channel
        };
        assert_eq!(smooth.at(0.5), 2.0);
    }

    #[test]
    fn a_cancelled_animation_stops_and_a_new_one_takes_its_channels() {
        let mut animations = Animations::default();
        let channel = |key: &str| Channel {
            key: key.into(),
            from: 0.0,
            to: 1.0,
            snaps: false,
        };
        let first = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Values(vec![channel("x")]),
        );
        let second = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Values(vec![channel("x"), channel("y")]),
        );
        // The second took the first's only channel: the first has ended.
        assert!(!animations.cancel(first));
        assert!(animations.cancel(second));
        assert!(animations.is_empty());
    }

    #[test]
    fn a_call_waiting_for_an_animation_learns_how_it_ended() {
        let mut animations = Animations::default();
        let values = || {
            Track::Values(vec![Channel {
                key: "x".into(),
                from: 0.0,
                to: 1.0,
                snaps: false,
            }])
        };
        let first = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values());
        animations.wait_for(first);
        assert_eq!(animations.outcome(first), None);
        let second = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values());
        animations.wait_for(second);
        assert_eq!(animations.outcome(first), Some("replaced"));
        animations.cancel(second);
        assert_eq!(animations.outcome(second), Some("cancelled"));
        // An outcome is answered once; one no call waits for is not kept.
        assert_eq!(animations.outcome(second), None);
        let third = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values());
        animations.cancel(third);
        assert_eq!(animations.outcome(third), None);
    }

    #[test]
    fn a_demonstration_opened_again_does_not_take_the_old_ones_channels() {
        let mut animations = Animations::default();
        let values = || {
            Track::Values(vec![Channel {
                key: "x".into(),
                from: 0.0,
                to: 1.0,
                snaps: false,
            }])
        };
        let first = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values());
        let second = animations.start("p/a".into(), 2, 1.0, Easing::Linear, values());
        // The second is a new viewer of the same demonstration: the first keeps its channel.
        assert_eq!(animations.running.len(), 2);
        animations.wait_for(first);
        assert!(animations.cancel(first));
        assert_eq!(animations.outcome(first), Some("cancelled"));
        assert!(animations.cancel(second));
    }

    #[test]
    fn playback_interrupts_value_tracks_and_the_main_camera_and_keeps_the_free_one() {
        let mut animations = Animations::default();
        let values = Track::Values(vec![Channel {
            key: "x".into(),
            from: 0.0,
            to: 1.0,
            snaps: false,
        }]);
        let values = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values);
        animations.wait_for(values);
        let main = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Camera {
                main: Some((
                    Pose::of_main(&OrbitCamera::default()),
                    Pose::of_main(&OrbitCamera::default()),
                )),
                free: None,
            },
        );
        animations.wait_for(main);
        let free = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Camera {
                main: None,
                free: Some((
                    Pose::of_free(&FreeCamera::default()),
                    Pose::of_free(&FreeCamera::default()),
                )),
            },
        );
        animations.wait_for(free);
        animations.playback_started("p/a", 1);
        assert_eq!(animations.outcome(values), Some("interrupted"));
        assert_eq!(animations.outcome(main), Some("interrupted"));
        assert_eq!(animations.outcome(free), None);
        assert_eq!(animations.running.len(), 1);
        assert!(animations.cancel(free));
    }

    #[test]
    fn playback_does_not_interrupt_another_demonstrations_animations() {
        let mut animations = Animations::default();
        let values = || {
            Track::Values(vec![Channel {
                key: "x".into(),
                from: 0.0,
                to: 1.0,
                snaps: false,
            }])
        };
        let earlier = animations.start("p/a".into(), 1, 1.0, Easing::Linear, values());
        animations.wait_for(earlier);
        let current = animations.start("p/a".into(), 2, 1.0, Easing::Linear, values());
        animations.wait_for(current);
        animations.playback_started("p/a", 2);
        assert_eq!(animations.outcome(earlier), Some("stopped"));
        assert_eq!(animations.outcome(current), Some("interrupted"));
        assert!(animations.running.is_empty());
    }

    #[test]
    fn playback_keeps_the_free_camera_of_a_track_that_also_moved_the_main_one() {
        let mut animations = Animations::default();
        let both = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Camera {
                main: Some((
                    Pose::of_main(&OrbitCamera::default()),
                    Pose::of_main(&OrbitCamera::default()),
                )),
                free: Some((
                    Pose::of_free(&FreeCamera::default()),
                    Pose::of_free(&FreeCamera::default()),
                )),
            },
        );
        animations.wait_for(both);
        animations.playback_started("p/a", 1);
        assert_eq!(animations.outcome(both), None);
        assert_eq!(animations.running.len(), 1);
        let animation = &animations.running[0];
        assert!(animation.interrupted);
        assert!(matches!(
            &animation.track,
            Track::Camera {
                main: None,
                free: Some(_),
                ..
            }
        ));
        assert!(animations.cancel(both));
        assert_eq!(animations.outcome(both), Some("cancelled"));
    }

    #[test]
    fn a_move_between_finite_ends_near_the_limit_stays_finite() {
        let (a, b) = (-3e38_f32, 3e38_f32);
        assert_eq!(lerp(a, b, 0.0), a);
        assert_eq!(lerp(a, b, 1.0), b);
        assert!(lerp(a, b, 0.25).is_finite());
        let channel = Channel {
            key: "x".into(),
            from: a,
            to: b,
            snaps: false,
        };
        assert_eq!(channel.at(1.0), b);
    }

    /// A camera track moving `main` and/or `free`, from and to the default poses.
    fn camera_track(main: bool, free: bool) -> Track {
        Track::Camera {
            main: main.then(|| {
                let pose = Pose::of_main(&OrbitCamera::default());
                (pose, pose)
            }),
            free: free.then(|| {
                let pose = Pose::of_free(&FreeCamera::default());
                (pose, pose)
            }),
        }
    }

    #[test]
    fn a_camera_another_source_moved_is_let_go_and_its_own_steps_are_not() {
        let mut animations = Animations::default();
        let both = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            camera_track(true, true),
        );
        // Its own steps moved both cameras: it keeps them.
        let own = Moved {
            main: vec![Source::Animation(both)],
            free: vec![Source::Animation(both)],
            playback_started: false,
        };
        animations.observe(&own, "p/a", 1);
        assert!(matches!(
            animations.running[0].track,
            Track::Camera {
                main: Some(_),
                free: Some(_)
            }
        ));
        // The user moved the main camera: only that one is let go.
        let user = Moved {
            main: vec![Source::User],
            ..Moved::default()
        };
        animations.observe(&user, "p/a", 1);
        assert!(matches!(
            animations.running[0].track,
            Track::Camera {
                main: None,
                free: Some(_)
            }
        ));
        // An agent's `camera.set` of the free one lets go of the last.
        let agent = Moved {
            free: vec![Source::Agent(Some("probe".into()))],
            ..Moved::default()
        };
        animations.observe(&agent, "p/a", 1);
        assert!(matches!(
            animations.running[0].track,
            Track::Camera {
                main: None,
                free: None
            }
        ));
    }

    #[test]
    fn playback_seen_before_a_move_interrupts_the_track() {
        let mut animations = Animations::default();
        let both = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            camera_track(true, true),
        );
        animations.wait_for(both);
        let values = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            Track::Values(vec![Channel {
                key: "x".into(),
                from: 0.0,
                to: 1.0,
                snaps: false,
            }]),
        );
        animations.wait_for(values);
        // The user moved the main camera and the playback started since the last look: the playback took it.
        let moved = Moved {
            main: vec![Source::User],
            free: Vec::new(),
            playback_started: true,
        };
        animations.observe(&moved, "p/a", 1);
        assert_eq!(animations.outcome(values), Some("interrupted"));
        assert!(animations.running[0].interrupted);
    }

    #[test]
    fn moves_before_a_start_are_read_before_it() {
        let mut animations = Animations::default();
        let first = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            camera_track(false, true),
        );
        // The user's move before the second start ends the first one's hold, not the second's.
        let moved = Moved {
            free: vec![Source::User],
            ..Moved::default()
        };
        animations.observe(&moved, "p/a", 1);
        animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            camera_track(true, false),
        );
        let track = |index: usize| &animations.running[index].track;
        assert!(matches!(track(0), Track::Camera { free: None, .. }));
        assert!(matches!(track(1), Track::Camera { main: Some(_), .. }));
        assert!(animations.cancel(first));
    }

    #[test]
    fn a_track_let_go_before_the_playback_ends_moved_not_interrupted() {
        let mut animations = Animations::default();
        let id = animations.start(
            "p/a".into(),
            1,
            1.0,
            Easing::Linear,
            camera_track(false, true),
        );
        animations.wait_for(id);
        // The user moved its free camera, then the playback started: it let go of everything before.
        let moved = Moved {
            free: vec![Source::User],
            ..Moved::default()
        };
        animations.observe(&moved, "p/a", 1);
        let playback = Moved {
            playback_started: true,
            ..Moved::default()
        };
        animations.observe(&playback, "p/a", 1);
        assert_eq!(animations.outcome(id), None);
        crate::investigation::scoped(crate::values::tests::test_investigation(), || {
            let mut app = Viewer::for_clock_test();
            animations.tick(&mut app, "p/a", 1, Instant::now());
            assert_eq!(animations.outcome(id), Some("moved"));
        });
    }
}
