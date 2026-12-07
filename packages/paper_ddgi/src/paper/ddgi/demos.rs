//! What each demonstration of the DDGI investigation shows: the closed room lit
//! by the sun through its door and by the probes' indirect light (gpu.rs,
//! shaders/), the ceiling and front wall cut away from the camera.

pub mod atlas;
pub mod octahedral;
pub mod rays;
pub mod update;
pub mod weights;

use super::cpu::Grid;
use super::shot::Demo;
use glam::Vec3;
use lab::fetch::{Region, Source};
use lab::frame::{FrameContent, Statics};
use lab::layout::FrameUniforms;
use lab::scene::ids;
use lab::shot::ShotState;

/// The objects the cut-away hides from the camera (scenes/ddgi-room.toml's order): the ceiling, the front wall's
/// two sides, and its lintel. They still stop light and rays.
pub const HIDDEN: [usize; 4] = [1, 5, 6, 7];
/// The unused panel light (scenes/ddgi-room.toml's last object), never drawn.
pub const PANEL: usize = 10;

/// The raster-hidden mask of a shot: the panel, and the cut-away walls unless `ddgiWalls` shows them.
pub fn hidden_mask(state: &ShotState) -> u32 {
    let walls = if state.p("ddgiWalls") < 0.5 {
        HIDDEN.iter().fold(0, |m, &i| m | 1 << i)
    } else {
        0
    };
    walls | 1 << PANEL
}

pub fn build_frame(
    state: &ShotState,
    statics: &Statics,
    viewport: [f32; 2],
    pixel_scale: f32,
    time: f32,
) -> FrameContent {
    let objects = statics.scene.records();
    let lighting = statics.scene.lighting;
    let sky = lighting.ambient;
    let uniforms = FrameUniforms {
        camera: state.camera.camera_data(viewport),
        light_center_radiance: lighting.light.center.extend(0.0).to_array(),
        light_axis_u: lighting.light.axis_u.extend(0.0).to_array(),
        light_axis_v: lighting.light.axis_v.extend(0.0).to_array(),
        light_color: [0.0; 4],
        // The sky outside the door (common.wgsl's environmentRadiance reads it).
        ambient_color: [sky.x, sky.y, sky.z, 0.0],
        floor_params: [1.0, lighting.f0, 0.0, 1.0],
        overlay_params: [lighting.exposure, pixel_scale, time, 0.0],
        counts: [
            objects.len() as u32,
            ids::FLOOR as u32,
            0,
            hidden_mask(state),
        ],
        view_params: [1.0, 0.0, 0.0, 0.0],
    };
    let mut content = FrameContent::new(objects, uniforms);
    match Demo::of(state.demo) {
        Demo::Rays => rays::draw(state, &mut content),
        Demo::Atlas => atlas::draw(state, &mut content),
        Demo::Update => update::draw(state, &mut content),
        Demo::Weights => weights::draw(state, &mut content),
        Demo::Octahedral => octahedral::draw(state, &mut content),
        // The room, its reference, and the probes, bounces, and divergence shown by the scene pass alone.
        Demo::Room
        | Demo::Reference
        | Demo::Probes
        | Demo::Bounces
        | Demo::Divergence
        | Demo::Chebyshev => {}
    }
    content
}

/// Read `region` of `source` back after this frame (`FrameContent::fetch`), tagged with the program frame: the passes
/// change the probes' data every frame, so the read is asked again even while the view holds still.
pub fn read(
    content: &mut FrameContent,
    key: &str,
    source: Source,
    region: Region,
) -> Option<std::sync::Arc<lab::fetch::Fetched>> {
    content.fetch_tagged(key, source, region, Some(super::gpu::generation()))
}

/// The probe the demonstrations follow (`ddgiProbe`), if it is one of the grid's.
pub fn followed(state: &ShotState, grid: &Grid) -> Option<u32> {
    let p = state.p("ddgiProbe").round();
    (p >= 0.0 && (p as u32) < grid.probes()).then_some(p as u32)
}

/// The rays each probe last traced (as the plan clamps them), else the slider's count.
pub fn ray_count(state: &ShotState) -> u32 {
    // The rays the surfels were traced with: while the probes are frozen, not the slider's count.
    super::gpu::traced_rays().unwrap_or_else(|| (state.p("ddgiRays").round() as u32).clamp(8, 256))
}

/// One of a probe's rays as the frame left it: its direction, its distance (below 0: a miss), where it ends, and the
/// radiance its surfel sends back.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub dir: Vec3,
    pub t: f32,
    pub end: Vec3,
    pub radiance: Vec3,
}

/// Probe p's rays, read back from the surfel images (None until the reads land); a miss drawn `miss` metres long.
pub fn probe_rays(
    content: &mut FrameContent,
    state: &ShotState,
    p: u32,
    miss: f32,
) -> Option<Vec<Ray>> {
    let grid = Grid::of(state);
    let n = ray_count(state);
    let region = Region::rect(0, p, n, 1);
    // Every read asked for before any is used, so none is dropped.
    let position = read(
        content,
        "ddgi-rays-position",
        Source::image("surfelPosition", 0),
        region,
    );
    let normal = read(
        content,
        "ddgi-rays-normal",
        Source::image("surfelNormal", 0),
        region,
    );
    let radiance = read(
        content,
        "ddgi-rays-radiance",
        Source::image("surfelRadiance", 0),
        region,
    );
    let (position, normal, radiance) = (position?, normal?, radiance?);
    // Only reads of one program frame make rays; until all three are of the same one, the caller waits.
    if position.tag != normal.tag || normal.tag != radiance.tag {
        return None;
    }
    let origin = grid.position(p);
    (0..n)
        .map(|r| {
            let at = [r as i32, p as i32];
            let (s, m, e) = (position.texel(at)?, normal.texel(at)?, radiance.texel(at)?);
            // A hit's direction from its surfel; a miss keeps its direction in the normal image.
            let (dir, end) = if s.w < 0.0 {
                let d = m.truncate().normalize_or_zero();
                (d, origin + d * miss)
            } else {
                ((s.truncate() - origin) / s.w.max(1e-6), s.truncate())
            };
            Some(Ray {
                dir,
                t: s.w,
                end,
                radiance: e.truncate(),
            })
        })
        .collect()
}

/// A colour for a radiance, as the scene's tone map shows it.
pub fn shown(radiance: Vec3, exposure: f32) -> egui::Color32 {
    let [r, g, b] = lab::scene::display_rgb(radiance, exposure);
    egui::Color32::from_rgb(r, g, b)
}

/// A colour for each ray's radiance, scaled so the brightest ray shows at full brightness (the surfels' light is
/// faint beside the sun's patch), and never darker than a dim grey, so every line stays visible.
pub fn ray_colours(rays: &[Ray]) -> Vec<egui::Color32> {
    let top = rays
        .iter()
        .map(|r| r.radiance.max_element())
        .fold(1e-6, f32::max);
    rays.iter()
        .map(|r| {
            let v = (r.radiance / top).clamp(Vec3::ZERO, Vec3::ONE);
            let c = v * 0.8 + Vec3::splat(0.2);
            egui::Color32::from_rgb(
                (c.x * 255.0) as u8,
                (c.y * 255.0) as u8,
                (c.z * 255.0) as u8,
            )
        })
        .collect()
}

/// The readout shown while a demonstration's reads have not landed yet.
/// The readout's note that the followed probe (`ddgiProbe`) is not one of this grid's probes.
pub fn outside(content: &mut FrameContent, state: &ShotState, grid: &Grid) {
    content.readout = Some(lab::frame::Readout {
        title: super::text::tr_with(
            "demos-probe_outside",
            lab::args!(
                probe = state.p("ddgiProbe").round() as i64,
                count = grid.probes()
            ),
        ),
        ..Default::default()
    });
}

pub fn waiting(content: &mut FrameContent) {
    content.readout = Some(lab::frame::Readout {
        title: super::text::tr("demos-waiting").into(),
        ..Default::default()
    });
}
