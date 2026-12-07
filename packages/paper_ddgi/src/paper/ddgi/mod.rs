//! DDGI, Dynamic Diffuse Global Illumination (Majercik, Guertin,
//! Nowrouzezahrai, and McGuire 2019, "Dynamic Diffuse Global Illumination with
//! Ray-Traced Irradiance Fields", JCGT 8(2)), implemented as the paper
//! describes it: a grid of probes, each tracing rays every frame, blending what
//! they see into octahedral irradiance and distance maps (Eq. 1), queried with
//! the backface, visibility (Chebyshev), and trilinear weights (§5.2).
//!
//! The passes are the lab program in `gpu` (shaders/ddgi_passes.wgsl), the scene
//! pass and what the passes share in shaders/ddgi_shading.wgsl; `cpu` mirrors
//! them. The demonstrations are `shot` and `demos`, the dock `controls`, the
//! paper's citation index source-index.json (written by source_index.py from
//! the PDF and the supplemental code), and the pseudo-code pseudocode/.

pub mod controls;
pub mod cpu;
pub mod demos;
pub mod gpu;
pub mod pseudocode;
pub mod script;
pub mod selftest;
pub mod shot;
pub mod sources;
pub mod text;
pub mod values;

use crate::paper::ddgi::text::tr;
use glam::Vec3;
use lab::controls::Dock;
use lab::demo::Demos;
use lab::frame::{FrameContent, Statics};
use lab::investigation::{Engine, Investigation, SelftestOptions, Wording};
use lab::pseudocode::Listing;
use lab::shot::{PanelMode, ShotState};
use lab::sources::SourceIndex;
use shot::Demo;

pub struct Ddgi;

pub static DDGI: Ddgi = Ddgi;

static WORDING: Wording = Wording {
    engine_short: "Paper",
    engine_tag: "DDGI",
    checkout_dir: "",
};

impl Investigation for Ddgi {
    fn engine(&self) -> &'static Engine {
        &crate::paper::PAPERS
    }

    fn id(&self) -> &'static str {
        "ddgi"
    }

    fn title(&self) -> &'static str {
        tr("investigation-title")
    }

    fn summary(&self) -> &'static str {
        tr("investigation-summary")
    }

    fn wording(&self) -> &'static Wording {
        &WORDING
    }

    fn footer(&self) -> &'static str {
        tr("investigation-footer")
    }

    fn sources(&self) -> &'static SourceIndex {
        sources::INDEX.get()
    }

    fn listings(&self) -> &'static [Listing] {
        pseudocode::all()
    }

    fn package(&self) -> Option<&'static str> {
        Some("paper_ddgi")
    }

    fn demo_specs(&self) -> Option<&'static Demos> {
        Some(shot::demos())
    }

    fn text(&self, key: &'static str) -> &'static str {
        text::tr_key(key)
    }

    fn script_natives(
        &self,
        natives: &mut lab::script::lamlet::embed::NativeRegistry,
    ) -> Result<(), lab::script::lamlet::embed::Error> {
        script::register(natives)
    }

    fn movable_objects(&self) -> bool {
        // Its passes trace the frame's object records, which the lab poses where the viewer moved them.
        true
    }

    fn math_reads_frame(&self, _scene: &str) -> bool {
        // Its math scene computes on its own example (script.rs, through cpu.rs); it never reads the frame.
        false
    }

    fn backdrop(&self, t: f32) -> Option<ShotState> {
        // The title screen's backdrop: the room, the sun moving across the door, the camera turning slowly.
        let mut state = shot::for_demo(Demo::Room);
        state.panel = PanelMode::Hidden;
        state.camera.yaw += 2.0 * (t * 0.05).sin();
        state.set("ddgiSunAzimuth", 30.0 * (t * 0.1).sin());
        Some(state)
    }

    fn build_frame(
        &self,
        state: &ShotState,
        statics: &Statics,
        viewport: [f32; 2],
        pixel_scale: f32,
        time: f32,
    ) -> FrameContent {
        demos::build_frame(state, statics, viewport, pixel_scale, time)
    }

    fn pass_about(&self, node: &str) -> Option<&'static str> {
        Some(match node {
            "ddgiForwardFS" => tr("pass-ddgiForwardFS"),
            "ddgiTrace" => tr("pass-ddgiTrace"),
            "ddgiShade" => tr("pass-ddgiShade"),
            "ddgiUpdateIrradiance" => tr("pass-ddgiUpdateIrradiance"),
            "ddgiUpdateDistance" => tr("pass-ddgiUpdateDistance"),
            "ddgiGuttersIrradiance" | "ddgiGuttersDistance" => tr("pass-ddgiGutters"),
            "ddgiPick" => tr("pass-ddgiPick"),
            _ => return None,
        })
    }

    fn shading_hooks(&self) -> &'static [(&'static str, lab::investigation::ShadingHook)] {
        gpu::HOOKS
    }

    /// A click picks the probe sphere under it (when the probes are shown), else the surface point under it as X,
    /// which the query demonstrations follow.
    fn click(
        &self,
        _shown: &ShotState,
        state: &mut ShotState,
        content: &FrameContent,
        _statics: &Statics,
        projector: &lab::camera::Projector,
        pixel: glam::Vec2,
    ) -> bool {
        let (eye, dir) = projector.ray(pixel);
        // Only what the camera shows: the cut-away walls still stop the probes' rays, but not a click.
        let mask = demos::hidden_mask(state);
        let shown: Vec<_> = (content.objects.iter().enumerate())
            .filter(|&(i, _)| mask & (1 << i) == 0)
            .map(|(_, o)| *o)
            .collect();
        let hit = lab::scene::trace_scene(&shown, eye, dir, 100.0, lab::scene::NO_HIT);
        let t_max = if hit.is_hit() {
            hit.t
        } else {
            100.0
        };
        if state.p("ddgiShowProbes") > 0.0
            && let Some(p) = probe_under(state, eye, dir, t_max)
        {
            state.set("ddgiProbe", p as f32);
            return true;
        }
        if !hit.is_hit() {
            return false;
        }
        let x = eye + dir * hit.t;
        let n = if hit.normal.dot(dir) > 0.0 {
            -hit.normal
        } else {
            hit.normal
        };
        for (key, v) in [
            ("ddgiPointX", x.x),
            ("ddgiPointY", x.y),
            ("ddgiPointZ", x.z),
            ("ddgiNormalX", n.x),
            ("ddgiNormalY", n.y),
            ("ddgiNormalZ", n.z),
        ] {
            state.set(key, v);
        }
        true
    }

    fn dock(&self, dock: &mut Dock, ui: &mut egui::Ui) {
        controls::parameters(dock, ui);
    }

    fn selftest(&self, options: &SelftestOptions) -> anyhow::Result<bool> {
        selftest::run(options)
    }
}

/// The probe sphere nearest along a ray, before `t_max` (ddgi_shading.wgsl `ddgiProbeHit`).
fn probe_under(state: &ShotState, eye: Vec3, dir: Vec3, t_max: f32) -> Option<u32> {
    let grid = cpu::Grid::of(state);
    let r = state.p("ddgiProbeRadius");
    let mut best = (None, t_max);
    for p in 0..grid.probes() {
        // The ray's nearer crossing of probe p's sphere, if it is ahead and nearer than the best so far.
        let oc = eye - grid.position(p);
        let b = oc.dot(dir);
        let h = b * b - oc.dot(oc) + r * r;
        let t = -b - h.max(0.0).sqrt();
        if h >= 0.0 && t > 0.0 && t < best.1 {
            best = (Some(p), t);
        }
    }
    best.0
}
