//! DDGI's passes as the lab program (shaders/ddgi_passes.wgsl): the plan that
//! dispatches them each frame in the paper's order (§4, p8): trace the probes'
//! rays, shade their surfels, blend them into the irradiance and distance
//! texels (Eq. 1), and fill the tiles' gutters; then the query at the points
//! the demonstrations and the selftest name.

use super::cpu::{self, DISTANCE_ATLAS, DISTANCE_SIDE, Grid, IRRADIANCE_ATLAS, IRRADIANCE_SIDE};
use glam::{Mat3, Vec3};
use lab::investigation::{Element, ProgramCommand, ProgramFrame};
use lab::shot::ShotState;
use lab::utility::program;
use std::sync::Mutex;

/// The functions shading.toml names.
pub static HOOKS: &[(&str, lab::investigation::ShadingHook)] = &[(
    "plan",
    lab::investigation::ShadingHook::Program {
        init: || Box::new(Plan::default()),
        plan: |state, frame| {
            state
                .downcast_mut::<Plan>()
                .expect("the DDGI plan")
                .frame(frame)
        },
    },
)];

/// The most points the pick pass evaluates (shading.toml's ddgiPoints: three vec4 each).
pub const MAX_POINTS: usize = 64;
/// Vectors per point in ddgiPickOut (ddgi_passes.wgsl `DDGI_PICK_STRIDE`).
pub const PICK_STRIDE: usize = 17;

/// Points the selftest adds after the demonstrations' picked point: position, normal, direction to the viewer.
pub static EXTRA_POINTS: Mutex<Vec<[Vec3; 3]>> = Mutex::new(Vec::new());

/// While the probes are frozen (`ddgiUpdate` 0), a frame that starts from nothing still updates them this many
/// times, under the baked sun (`ddgiBakeAzimuth`, `ddgiBakeElevation`), then stops: the probes baked, the scene's
/// sun free to move away from them. Under the program's warm-up (shading.toml), so a frame drawn alone shows them
/// baked.
pub const BAKE_FRAMES: u32 = 150;

/// The values the path-traced reference depends on: while none of them (nor the camera) changes, its frames are
/// averaged.
const REFERENCE_KEYS: &[&str] = &[
    "ddgiSunAzimuth",
    "ddgiSunElevation",
    "ddgiSunIntensity",
    "ddgiDirect",
    "ddgiIndirect",
    "ddgiWalls",
];

/// What the plan keeps from frame to frame: the frame's number (the seed of its rotation when the shot names
/// none), the frames since the probes last started from nothing, and what the reference's averaged frames were
/// drawn with and how many there are.
#[derive(Default)]
pub struct Plan {
    frame: u32,
    since_reset: u32,
    still: Option<Vec<u32>>,
    averaged: u32,
}

/// What a reference frame of `state` is drawn with: its camera and the values its image depends on.
fn signature(state: &ShotState, viewport: [u32; 2]) -> Vec<u32> {
    let c = state
        .camera
        .camera_data([viewport[0] as f32, viewport[1] as f32]);
    let mut out: Vec<u32> = c
        .world_to_clip
        .iter()
        .flatten()
        .map(|x| x.to_bits())
        .collect();
    out.extend(REFERENCE_KEYS.iter().map(|k| state.p(k).to_bits()));
    out
}

/// The frame's seed: the shot's, or the frame's number.
pub fn seed(state: &ShotState, frame: u32) -> u32 {
    if state.p("ddgiSeed") >= 0.0 {
        state.p("ddgiSeed") as u32
    } else {
        frame
    }
}

/// The sun the probes' surfels are lit by: the scene's while they update, else the baked one.
pub fn probe_sun(state: &ShotState) -> Vec3 {
    if state.p("ddgiUpdate") > 0.5 {
        cpu::sun_direction(state.p("ddgiSunAzimuth"), state.p("ddgiSunElevation"))
    } else {
        cpu::sun_direction(state.p("ddgiBakeAzimuth"), state.p("ddgiBakeElevation"))
    }
}

/// The picked point of a shot: position, normal, direction to the camera.
pub fn picked(state: &ShotState) -> [Vec3; 3] {
    let x = Vec3::new(
        state.p("ddgiPointX"),
        state.p("ddgiPointY"),
        state.p("ddgiPointZ"),
    );
    let n = Vec3::new(
        state.p("ddgiNormalX"),
        state.p("ddgiNormalY"),
        state.p("ddgiNormalZ"),
    )
    .try_normalize()
    .unwrap_or(Vec3::Y);
    let eye = Vec3::from(state.camera.camera_data([16.0, 9.0]).position);
    [x, n, (eye - x).try_normalize().unwrap_or(n)]
}

/// The words every pass shares: rays, probes, the pass's own word, the rotation (column by column), the sun.
fn words(rays: u32, probes: u32, own: u32, rotation: Mat3, sun: Vec3) -> Vec<u32> {
    let mut w = vec![rays, probes, own];
    w.extend(rotation.to_cols_array().iter().map(|x| x.to_bits()));
    w.extend(sun.to_array().iter().map(|x| x.to_bits()));
    w
}

fn dispatch(pass: &'static str, size: [u32; 2], side: u32, words: &[u32]) -> ProgramCommand {
    program::dispatch(pass, 0, program::groups(size, side), words)
}

impl Plan {
    /// The reference's pass: its average goes on while nothing changes, and starts again when anything does.
    fn reference(&mut self, state: &ShotState, viewport: [u32; 2]) -> ProgramCommand {
        let sig = signature(state, viewport);
        self.averaged = if self.still.as_ref() == Some(&sig) {
            self.averaged.saturating_add(1)
        } else {
            0
        };
        self.still = Some(sig);
        let words = [viewport[0], viewport[1], self.averaged, self.frame];
        dispatch("ddgiReference", viewport, 8, &words)
    }

    fn frame(&mut self, f: &ProgramFrame) -> Vec<ProgramCommand> {
        let state = f.state;
        let grid = Grid::of(state);
        let rays = (state.p("ddgiRays").round() as u32).clamp(8, 256);
        let probes = grid.probes();
        let mut out = Vec::new();
        // A frame that stands alone starts from nothing: empty atlases, the first seed.
        if !f.history {
            for image in ["irradiance", "irradianceNew", "distance", "distanceNew"] {
                out.push(ProgramCommand::Clear(Element::all(image)));
            }
            self.frame = 0;
            self.since_reset = 0;
            self.still = None;
        }
        let first = (self.since_reset == 0) as u32;
        let rotation = cpu::rotation(seed(state, self.frame));
        let sun = probe_sun(state);
        self.frame = self.frame.wrapping_add(1);
        let update = state.p("ddgiUpdate") > 0.5 || self.since_reset < BAKE_FRAMES;
        if update {
            self.since_reset = self.since_reset.saturating_add(1);
            let w = words(rays, probes, first, rotation, sun);
            out.push(dispatch("ddgiTrace", [rays, probes], 8, &w));
            out.push(dispatch("ddgiShade", [rays, probes], 8, &w));
            out.push(dispatch("ddgiUpdateIrradiance", IRRADIANCE_ATLAS, 8, &w));
            out.push(dispatch("ddgiUpdateDistance", DISTANCE_ATLAS, 8, &w));
            let w = words(rays, probes, IRRADIANCE_SIDE as u32, rotation, sun);
            out.push(dispatch("ddgiGuttersIrradiance", IRRADIANCE_ATLAS, 8, &w));
            let w = words(rays, probes, DISTANCE_SIDE as u32, rotation, sun);
            out.push(dispatch("ddgiGuttersDistance", DISTANCE_ATLAS, 8, &w));
        }
        if state.p("ddgiReference") > 0.5 {
            out.push(self.reference(state, f.viewport));
        }
        // The points: the picked one, then the selftest's; uploaded every frame (a plan may be planned again).
        let mut points = vec![picked(state)];
        points.extend(EXTRA_POINTS.lock().expect("the points").iter().copied());
        points.truncate(MAX_POINTS);
        let mut data = Vec::with_capacity(points.len() * 12);
        for p in &points {
            for v in p {
                data.extend([v.x, v.y, v.z, 0.0].map(f32::to_bits));
            }
        }
        out.push(ProgramCommand::Upload {
            buffer: Element::of("ddgiPoints", 0),
            offset: 0,
            words: data,
        });
        let count = points.len() as u32;
        let w = words(rays, probes, count, rotation, sun);
        out.push(dispatch("ddgiPick", [count, 1], 64, &w));
        out
    }
}
