//! The WGSL passes against cpu.rs, on the GPU's own inputs read back after a
//! frame of the room: the rays and their surfels (§4.2), the surfels' shading
//! (§4.3), Eq. 1 on every irradiance texel and the distances' update (§4.4),
//! the blend with the old value, the gutters (Fig. 3), and the query (§5.2) at
//! points spread through the room.

use super::super::cpu::{self, Atlas, DISTANCE_SIDE, Grid, IRRADIANCE_SIDE, Weights};
use super::super::gpu;
use super::super::shot::{self, Demo};
use anyhow::{Result, anyhow};
use glam::{Vec2, Vec3, Vec4};
use lab::renderer::Renderer;
use lab::shot::ShotState;
use lab::utility::selftest::{Report, Rng, request, still_timeline};
use serde_json::json;

/// The size frames are drawn at (the passes do not depend on it).
const SIZE: [u32; 2] = [320, 180];
/// The fixed seed of the checked frames' rotation.
const SEED: f32 = 17.0;

/// A program image read back as floats, four a texel.
struct Image {
    size: [u32; 2],
    texels: Vec<Vec4>,
}

impl Image {
    fn at(&self, q: [i32; 2]) -> Vec4 {
        self.texels[q[1] as usize * self.size[0] as usize + q[0] as usize]
    }

    fn atlas(self) -> Atlas {
        Atlas {
            size: self.size,
            texels: self.texels,
        }
    }
}

fn read(renderer: &Renderer, name: &str, format: wgpu::TextureFormat) -> Result<Image> {
    let (bytes, size) = renderer
        .read_program(name, 0)
        .ok_or_else(|| anyhow!("no image {name}"))?;
    let floats = lab::fetch::decode(format, &bytes);
    Ok(Image {
        size: [size[0], size[1]],
        texels: floats
            .chunks(4)
            .map(|c| Vec4::new(c[0], c[1], c[2], c[3]))
            .collect(),
    })
}

fn surfels(renderer: &Renderer, name: &str) -> Result<Image> {
    read(renderer, name, wgpu::TextureFormat::Rgba32Float)
}

fn atlas(renderer: &Renderer, name: &str) -> Result<Image> {
    read(renderer, name, wgpu::TextureFormat::Rgba16Float)
}

/// Whether a half-float texel holds the f32 value `want` (its rounding, and the sums' order).
fn close(got: f32, want: f32) -> bool {
    (got - want).abs() <= 2e-3 * want.abs() + 2e-4
}

/// The checked shot: the room at a fixed seed, the frame starting from nothing (α = 0 on its first frame).
fn shot() -> ShotState {
    let mut state = shot::for_demo(Demo::Room);
    state.set("ddgiSeed", SEED);
    state
}

/// A renderer of the room, with its scene's objects.
fn renderer() -> Result<(Renderer, Vec<lab::layout::ObjectData>)> {
    let gpu = lab::gpu::Gpu::new(lab::gpu::instance(None), None)?;
    let statics = lab::frame::Statics::prepare(
        lab::scene::SceneId::from_resource("paper_ddgi.scene/ddgi-room")
            .ok_or_else(|| anyhow!("no DDGI room"))?,
    )?;
    let objects = statics.scene.records();
    Ok((Renderer::new(gpu, statics, SIZE[0], SIZE[1])?, objects))
}

pub fn check(report: &mut Report) -> Result<()> {
    let (mut renderer, objects) = renderer()?;
    let still = still_timeline(SIZE[0], SIZE[1]);
    // One bounce first: the surfels lit by the sun alone, which the CPU shades without the atlases.
    let mut state = shot();
    state.set("ddgiMultiBounce", 0.0);
    renderer.render_frame(request(&state, &still), None);
    let grid = Grid::of(&state);
    let rotation = cpu::rotation(SEED as u32);
    let rays = (state.p("ddgiRays").round() as u32).clamp(8, 256);
    let position = surfels(&renderer, "surfelPosition")?;
    let normal = surfels(&renderer, "surfelNormal")?;
    let radiance = surfels(&renderer, "surfelRadiance")?;
    let frame = Frame {
        grid,
        rays,
        rotation,
        position,
        normal,
        radiance,
    };
    check_trace(report, &frame, &objects);
    check_shade(report, &frame, &objects, &state);
    // Then the full method, its probes converged, the selftest's points added to the pick.
    let points = points();
    *gpu::EXTRA_POINTS.lock().expect("the points") = points.clone();
    let mut state = shot();
    state.set("ddgiHysteresis", 0.0);
    renderer.render_frame(request(&state, &still), None);
    let frame = Frame {
        position: surfels(&renderer, "surfelPosition")?,
        normal: surfels(&renderer, "surfelNormal")?,
        radiance: surfels(&renderer, "surfelRadiance")?,
        ..frame
    };
    check_update(report, &frame, &renderer, &state, 0.0, None)?;
    check_gutters(report, &frame, &renderer)?;
    check_query(report, &frame, &renderer, &state, &points)?;
    // Eq. 1's blend: the next frame, built on this one, at α = 0.95, the sun off and the rays turned another way, so
    // its rays' means (light and distance) differ from the old values and the blend is told apart from both.
    let old = atlas(&renderer, "irradiance")?;
    let old_distance = atlas(&renderer, "distance")?;
    state.set("ddgiHysteresis", 0.95);
    state.set("ddgiSunIntensity", 0.0);
    state.set("ddgiSeed", SEED + 1.0);
    let mut next = request(&state, &still);
    next.history = true;
    renderer.render_frame(next, None);
    let frame = Frame {
        position: surfels(&renderer, "surfelPosition")?,
        normal: surfels(&renderer, "surfelNormal")?,
        radiance: surfels(&renderer, "surfelRadiance")?,
        rotation: cpu::rotation(SEED as u32 + 1),
        ..frame
    };
    check_update(
        report,
        &frame,
        &renderer,
        &state,
        0.95,
        Some([&old, &old_distance]),
    )?;
    let before = [old.atlas(), old_distance.atlas()];
    check_shade_bounces(report, &frame, &objects, &state, &before);
    gpu::EXTRA_POINTS.lock().expect("the points").clear();
    Ok(())
}

/// What a frame's checks share: the grid, the rays and their rotation, and the surfels read back.
struct Frame {
    grid: Grid,
    rays: u32,
    rotation: glam::Mat3,
    position: Image,
    normal: Image,
    radiance: Image,
}

impl Frame {
    /// Each ray of probe p: its direction, and its surfel's distance (-1 for a miss) and radiance.
    fn rays_of(&self, p: u32) -> Vec<(Vec3, f32, Vec3)> {
        (0..self.rays)
            .map(|r| {
                let q = [r as i32, p as i32];
                let d = cpu::ray_direction(self.rotation, r, self.rays);
                (d, self.position.at(q).w, self.radiance.at(q).truncate())
            })
            .collect()
    }
}

/// §4.2: each ray leaves its probe in the direction the CPU's rotated spiral gives, and stops where the CPU's
/// trace of the room stops it.
fn check_trace(report: &mut Report, f: &Frame, objects: &[lab::layout::ObjectData]) {
    let (mut total, mut agree, mut worst_dir) = (0, 0, 0.0f32);
    for p in 0..f.grid.probes() {
        let origin = f.grid.position(p);
        for r in 0..f.rays {
            // The GPU's hit against the CPU's ray from the same probe.
            let q = [r as i32, p as i32];
            let s = f.position.at(q);
            let d = cpu::ray_direction(f.rotation, r, f.rays);
            let hit = lab::scene::trace_scene(objects, origin, d, 100.0, lab::scene::NO_HIT);
            total += 1;
            if s.w < 0.0 {
                agree += i32::from(!hit.is_hit());
                continue;
            }
            worst_dir = worst_dir.max(((s.truncate() - origin) / s.w - d).length());
            agree += i32::from(hit.is_hit() && (hit.t - s.w).abs() <= 1e-3 * hit.t.max(1.0));
        }
    }
    report.check(
        "the probe rays (§4.2): every surfel lies along the CPU's rotated spiral direction, at the CPU trace's distance",
        worst_dir < 1e-3 && agree * 1000 >= total * 998,
        json!({"rays": total, "agree": agree, "worstDirection": worst_dir}),
    );
}

/// §4.3 with one bounce: a surfel's radiance is its albedo over π times the sun's irradiance there (the sun's
/// cosine and its shadow ray, traced on the CPU); a miss sees the sky.
fn check_shade(
    report: &mut Report,
    f: &Frame,
    objects: &[lab::layout::ObjectData],
    state: &ShotState,
) {
    let sun = gpu::probe_sun(state);
    let intensity = state.p("ddgiSunIntensity");
    let color = Vec3::new(1.0, 0.93, 0.82);
    let (mut hits, mut agree, mut sunlit) = (0, 0, 0);
    for p in 0..f.grid.probes() {
        for r in 0..f.rays {
            let q = [r as i32, p as i32];
            let m = f.normal.at(q);
            if m.w < 0.0 {
                continue;
            }
            // The CPU's shading of the GPU's surfel: albedo / π · sun · cos · shadow.
            let (x, n, object) = (f.position.at(q).truncate(), m.truncate(), m.w as u32);
            let c = n.dot(sun).max(0.0);
            let lit = c > 0.0 && shadow_clear(objects, x + n * 2e-3, sun, object);
            let albedo = Vec3::from_slice(&objects[object as usize].albedo_roughness[..3]);
            let want =
                albedo / std::f32::consts::PI * color * intensity * c * f32::from(u8::from(lit));
            let got = f.radiance.at(q).truncate();
            hits += 1;
            sunlit += i32::from(lit);
            agree +=
                i32::from((got - want).abs().max_element() <= 1e-3 * want.max_element() + 1e-5);
        }
    }
    report.check(
        "the surfels' shading (§4.3), one bounce: albedo / π times the sun's cosine and shadow, as the CPU traces them",
        agree * 1000 >= hits * 995 && sunlit > 0,
        json!({"surfels": hits, "sunlit": sunlit, "agree": agree}),
    );
}

/// §4.3 with bounces: a surfel's radiance adds albedo / π times the query of the frame before's atlases at the
/// surfel, seen from its probe, to the sun's one bounce.
fn check_shade_bounces(
    report: &mut Report,
    f: &Frame,
    objects: &[lab::layout::ObjectData],
    state: &ShotState,
    before: &[Atlas; 2],
) {
    let sun = gpu::probe_sun(state);
    let intensity = state.p("ddgiSunIntensity");
    let color = Vec3::new(1.0, 0.93, 0.82);
    let weights = Weights::of(state);
    let (mut hits, mut agree, mut lit_by_probes) = (0, 0, 0);
    for p in 0..f.grid.probes() {
        for r in 0..f.rays {
            let q = [r as i32, p as i32];
            let m = f.normal.at(q);
            if m.w < 0.0 {
                continue;
            }
            // The CPU's shading of the GPU's surfel: the sun's bounce and the old probes' irradiance there.
            let (x, n, object) = (f.position.at(q).truncate(), m.truncate(), m.w as u32);
            let c = n.dot(sun).max(0.0);
            let lit = c > 0.0 && shadow_clear(objects, x + n * 2e-3, sun, object);
            let direct = color * intensity * c * f32::from(u8::from(lit));
            let dir = cpu::ray_direction(f.rotation, r, f.rays);
            let indirect =
                cpu::query(&f.grid, &before[0], &before[1], weights, [x, n, -dir]).irradiance;
            let albedo = Vec3::from_slice(&objects[object as usize].albedo_roughness[..3]);
            let want = albedo / std::f32::consts::PI * (direct + indirect);
            let got = f.radiance.at(q).truncate();
            hits += 1;
            lit_by_probes += i32::from(indirect.max_element() > 1e-4);
            agree +=
                i32::from((got - want).abs().max_element() <= 5e-3 * want.max_element() + 1e-4);
        }
    }
    report.check(
        "the surfels' shading (§4.3) with bounces: the sun's bounce plus albedo / π times the CPU's query of the frame before's probes",
        hits > 0 && agree * 1000 >= hits * 995 && lit_by_probes * 2 >= hits,
        json!({"surfels": hits, "litByProbes": lit_by_probes, "agree": agree}),
    );
}

/// Whether a shadow ray from x toward the sun is clear of every occluder but the surfel's own object
/// (common.wgsl `shadowVisibility`).
fn shadow_clear(objects: &[lab::layout::ObjectData], x: Vec3, l: Vec3, own: u32) -> bool {
    objects.iter().enumerate().all(|(i, o)| {
        i as u32 == own
            || !lab::scene::occludes_light(o)
            || lab::scene::intersect_object(o, x, l, 100.0).is_none()
    })
}

/// §4.4: every interior texel of the irradiance atlas is Eq. 1 of its probe's rays (the cosine-weighted mean,
/// blended with the old value at α), and every distance texel the cosine-power mean of the distances.
fn check_update(
    report: &mut Report,
    f: &Frame,
    renderer: &Renderer,
    state: &ShotState,
    alpha: f32,
    old: Option<[&Image; 2]>,
) -> Result<()> {
    let irradiance = atlas(renderer, "irradianceNew")?;
    let distance = atlas(renderer, "distanceNew")?;
    let sharpness = state.p("ddgiDepthSharpness");
    let far = f.grid.max_distance();
    let (mut texels, mut agree, mut dtexels, mut dagree) = (0, 0, 0, 0);
    // Texels whose blend is told apart from both its ends (the mean and the old value), by three tolerances.
    let apart = |a: f32, b: f32| (a - b).abs() > 3.0 * (2e-3 * b.abs() + 2e-4);
    let (mut told, mut dtold) = (0, 0);
    for p in 0..f.grid.probes() {
        let rays = f.rays_of(p);
        let light: Vec<(Vec3, Vec3)> = rays.iter().map(|&(d, _, l)| (d, l)).collect();
        let hits: Vec<(Vec3, f32)> = rays.iter().map(|&(d, t, _)| (d, t)).collect();
        for y in 0..IRRADIANCE_SIDE {
            for x in 0..IRRADIANCE_SIDE {
                // Eq. 1 on the CPU, from the old value (the atlas before this frame, or nothing at α = 0).
                let q = f.grid.atlas_texel(p, [x, y], IRRADIANCE_SIDE);
                let before = old.map_or(Vec3::ZERO, |[o, _]| o.at(q).truncate());
                let mean =
                    cpu::irradiance_mean(cpu::texel_direction([x, y], IRRADIANCE_SIDE), &light);
                let want = mean.map_or(before, |m| cpu::blend(m, before, alpha));
                let got = irradiance.at(q).truncate();
                told += i32::from(mean.is_some_and(|m| {
                    (0..3).any(|k| apart(want[k], m[k]) && apart(want[k], before[k]))
                }));
                texels += 1;
                agree += i32::from((0..3).all(|k| close(got[k], want[k])));
            }
        }
        for y in 0..DISTANCE_SIDE {
            for x in 0..DISTANCE_SIDE {
                // The same for the distances' two moments.
                let q = f.grid.atlas_texel(p, [x, y], DISTANCE_SIDE);
                let before = old.map_or(Vec2::ZERO, |[_, o]| o.at(q).truncate().truncate());
                let t = cpu::texel_direction([x, y], DISTANCE_SIDE);
                let mean = cpu::distance_mean(t, &hits, sharpness, far);
                let want = mean.map_or(before, |m| cpu::blend(m, before, alpha));
                dtold += i32::from(mean.is_some_and(|m| {
                    (0..2).any(|k| apart(want[k], m[k]) && apart(want[k], before[k]))
                }));
                let got = distance.at(q);
                dtexels += 1;
                dagree += i32::from(close(got.x, want.x) && close(got.y, want.y));
            }
        }
    }
    let name = if old.is_some() {
        "Eq. 1's blend (§4.4): each irradiance and distance texel is (1 − α)·mean + α·old at α = 0.95, the old value read from the frame before"
    } else {
        "Eq. 1 (§4.4): each irradiance texel is the cosine-weighted mean of its probe's rays; each distance texel the cosine-power mean of the distances and their squares"
    };
    // The blend is checked only where it differs from both its ends: on at least a tenth of each atlas's texels.
    let telling = old.is_none() || (told * 10 >= texels && dtold * 10 >= dtexels);
    report.check(
        name,
        agree * 1000 >= texels * 999 && dagree * 1000 >= dtexels * 999 && telling,
        json!({"texels": texels, "agree": agree, "toldApart": told, "distanceTexels": dtexels, "distanceAgree": dagree, "distanceToldApart": dtold}),
    );
    Ok(())
}

/// Fig. 3: the atlas the frame reads holds each tile's interior unchanged and each gutter texel a copy of its
/// source.
fn check_gutters(report: &mut Report, f: &Frame, renderer: &Renderer) -> Result<()> {
    let mut wrong = 0;
    let mut texels = 0;
    for (new, done, side) in [
        ("irradianceNew", "irradiance", IRRADIANCE_SIDE),
        ("distanceNew", "distance", DISTANCE_SIDE),
    ] {
        let (new, done) = (atlas(renderer, new)?, atlas(renderer, done)?);
        for p in 0..f.grid.probes() {
            for y in -1..=side {
                for x in -1..=side {
                    // A texel of the frame's atlas against the interior texel it copies.
                    let source = f
                        .grid
                        .atlas_texel(p, cpu::gutter_source([x, y], side), side);
                    let q = f.grid.atlas_texel(p, [x, y], side);
                    texels += 1;
                    wrong += i32::from(done.at(q) != new.at(source));
                }
            }
        }
    }
    report.check(
        "the gutters (Fig. 3): each tile's interior is copied, and each gutter texel holds its source texel",
        wrong == 0,
        json!({"texels": texels, "wrong": wrong}),
    );
    Ok(())
}

/// Points through the room for the query: on the floor, on the walls, and in the air, with normals and views.
fn points() -> Vec<[Vec3; 3]> {
    let mut rng = Rng(0x9e7);
    (0..gpu::MAX_POINTS - 1)
        .map(|k| {
            let x = match k % 3 {
                0 => Vec3::new(rng.range(-2.9, 2.9), 0.0, rng.range(-2.9, 2.9)),
                1 => Vec3::new(-3.0, rng.range(0.1, 2.9), rng.range(-2.9, 2.9)),
                _ => Vec3::new(
                    rng.range(-2.5, 2.5),
                    rng.range(0.2, 2.8),
                    rng.range(-2.5, 2.5),
                ),
            };
            let n = match k % 3 {
                0 => Vec3::Y,
                1 => Vec3::X,
                _ => rng.unit(),
            };
            [x, n, (Vec3::new(0.0, 1.6, 5.0) - x).normalize()]
        })
        .collect()
}

/// §5.2: the GPU's query at each point (its irradiance, and its cage's probes and weights) matches the CPU's, from
/// the atlases the GPU read.
fn check_query(
    report: &mut Report,
    f: &Frame,
    renderer: &Renderer,
    state: &ShotState,
    points: &[[Vec3; 3]],
) -> Result<()> {
    let irradiance = atlas(renderer, "irradiance")?.atlas();
    let distance = atlas(renderer, "distance")?.atlas();
    let (bytes, _) = renderer
        .read_program("ddgiPickOut", 0)
        .ok_or_else(|| anyhow!("no ddgiPickOut"))?;
    let out: Vec<f32> = bytes
        .chunks(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let weights = Weights::of(state);
    let mut agree = 0;
    let mut worst = 0.0f32;
    for (i, point) in points.iter().enumerate() {
        // Point i is the pick's i + 1 (the demonstration's picked point is first).
        let base = 4 * gpu::PICK_STRIDE * (i + 1);
        let cpu = cpu::query(&f.grid, &irradiance, &distance, weights, *point);
        let got = Vec3::new(out[base], out[base + 1], out[base + 2]);
        let error = ((got - cpu.irradiance).abs() / cpu.irradiance.abs().max(Vec3::splat(1e-3)))
            .max_element();
        let probes = (0..8).all(|k| {
            let w = out[base + 4 + 8 * k + 3];
            out[base + 4 + 8 * k] as u32 == cpu.probes[k].probe
                && (w - cpu.probes[k].weight).abs() <= 1e-3 * cpu.probes[k].weight.max(1e-6)
        });
        worst = worst.max(error);
        agree += i32::from(error < 1e-3 && probes);
    }
    report.check(
        "the irradiance query (§5.2): at points on the floor, the walls, and in the air, the GPU's irradiance and each cage probe's weight match the CPU's from the same atlases",
        agree as usize * 100 >= points.len() * 98,
        json!({"points": points.len(), "agree": agree, "worstRelativeError": worst}),
    );
    Ok(())
}
