//! Animations an agent starts (`values.animate`, `camera.animate`): values and cameras moved from where they
//! are to where it asks over some seconds of the wall clock, a step on each poll of the hub (`Lab::tick`). A
//! whole number, a flag, or a choice jumps at the end; a yaw turns the short way round. The user's own drag of
//! the camera stops a camera animation.

use crate::camera::{FreeCamera, OrbitCamera};
use crate::viewer::App;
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

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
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
    /// The main and/or free camera between their ends, and each camera as the request found it or the last
    /// step left it (one found elsewhere was moved by the user, and the animation lets go of it).
    Camera {
        main: Option<(Pose, Pose)>,
        free: Option<(Pose, Pose)>,
        left_main: OrbitCamera,
        left_free: FreeCamera,
    },
}

/// One running animation.
pub struct Animation {
    pub id: u64,
    /// The investigation it was started on (`<package>/<path>`): another one's viewer ends it.
    pub investigation: String,
    pub started: Instant,
    pub seconds: f32,
    pub easing: Easing,
    pub track: Track,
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

    /// How animation `id` ended, once it has: finished, cancelled, replaced, stopped (its viewer went), or moved
    /// (the user took its camera); once.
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
    /// channels another one moves.
    pub fn start(
        &mut self,
        investigation: String,
        seconds: f32,
        easing: Easing,
        track: Track,
    ) -> u64 {
        self.next += 1;
        for running in &mut self.running {
            match (&mut running.track, &track) {
                (Track::Values(old), Track::Values(new)) => {
                    old.retain(|c| new.iter().all(|n| n.key != c.key));
                }
                (
                    Track::Camera { main, free, .. },
                    Track::Camera {
                        main: m, free: f, ..
                    },
                ) => {
                    if m.is_some() {
                        *main = None;
                    }
                    if f.is_some() {
                        *free = None;
                    }
                }
                _ => {}
            }
        }
        self.running.push(Animation {
            id: self.next,
            investigation,
            started: Instant::now(),
            seconds: seconds.max(0.0),
            easing,
            track,
        });
        // An animation left with nothing to move was replaced.
        let mut replaced = Vec::new();
        self.running.retain(|a| {
            let moves = match &a.track {
                Track::Values(channels) => !channels.is_empty(),
                Track::Camera { main, free, .. } => main.is_some() || free.is_some(),
            };
            if !moves {
                replaced.push((a.id, "replaced"));
            }
            moves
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

    /// Moves each animation of `investigation` to where it is at `now` on `app`; the others, and the finished,
    /// end.
    pub fn tick(&mut self, app: &mut App, investigation: &str, now: Instant) {
        let mut ended = Vec::new();
        self.running.retain_mut(|animation| {
            if animation.investigation != investigation {
                ended.push((animation.id, "stopped"));
                return false;
            }
            let elapsed = now
                .saturating_duration_since(animation.started)
                .as_secs_f32();
            let t = if animation.seconds > 0.0 {
                (elapsed / animation.seconds).min(1.0)
            } else {
                1.0
            };
            let eased = animation.easing.at(t);
            match &mut animation.track {
                Track::Values(channels) => {
                    for channel in channels.iter() {
                        let value = if t >= 1.0 {
                            channel.at(1.0)
                        } else {
                            channel.at(eased)
                        };
                        app.set_value(&channel.key, value);
                    }
                }
                Track::Camera {
                    main,
                    free,
                    left_main,
                    left_free,
                } => {
                    // A camera the user moved since the last step (or the request) is let go; only its own count.
                    if app.state.camera != *left_main {
                        *main = None;
                    }
                    if app.free_camera_shown() != *left_free {
                        *free = None;
                    }
                    if main.is_none() && free.is_none() {
                        ended.push((animation.id, "moved"));
                        return false;
                    }
                    if let Some((from, to)) = main {
                        app.place_camera(from.toward(to, eased).onto_main(app.state.camera));
                    }
                    if let Some((from, to)) = free {
                        let shown = app.free_camera_shown();
                        app.place_free_camera(from.toward(to, eased).onto_free(shown));
                    }
                    *left_main = app.state.camera;
                    *left_free = app.free_camera_shown();
                }
            }
            if t >= 1.0 {
                ended.push((animation.id, "finished"));
            }
            t < 1.0
        });
        self.end(ended);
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
            1.0,
            Easing::Linear,
            Track::Values(vec![channel("x")]),
        );
        let second = animations.start(
            "p/a".into(),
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
        let first = animations.start("p/a".into(), 1.0, Easing::Linear, values());
        animations.wait_for(first);
        assert_eq!(animations.outcome(first), None);
        let second = animations.start("p/a".into(), 1.0, Easing::Linear, values());
        animations.wait_for(second);
        assert_eq!(animations.outcome(first), Some("replaced"));
        animations.cancel(second);
        assert_eq!(animations.outcome(second), Some("cancelled"));
        // An outcome is answered once; one no call waits for is not kept.
        assert_eq!(animations.outcome(second), None);
        let third = animations.start("p/a".into(), 1.0, Easing::Linear, values());
        animations.cancel(third);
        assert_eq!(animations.outcome(third), None);
    }
}
