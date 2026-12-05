//! Section 5: the screen pass, the WGSL ports and the GPU's passes against the CPU model.

use super::*;

/// The screen pass: the WGSL port against screen.rs.
pub(super) fn check_screen_pass(
    report: &mut Report,
    options: &lab::investigation::SelftestOptions,
) -> Result<()> {
    let gpu = lab::gpu::Gpu::new(lab::gpu::instance(None), None)?;
    let mut renderer = lab::renderer::Renderer::new(
        gpu,
        lab::frame::Statics::prepare(lab::scene::SceneId::STUDY_ROOM)?,
        640,
        360,
    )?;
    let still = still_timeline(640, 360);
    renderer.render_frame(request(&shot::for_demo(Demo::Room), &still), None);
    gpu_passes(&mut *report, &renderer);
    check_still_identity(report, &mut renderer, &still);
    check_screen_samples(report, &mut renderer)?;

    check_light_pass(report, &mut renderer)?;
    check_probe_rays(report, &mut renderer)?;
    check_store(report, &mut renderer)?;
    // Every scene beat of a timeline, rendered at its middle: text, labels, listings, readouts.
    if let Some(path) = &options.timeline {
        let timeline = lab::shot::Timeline::load(path)?;
        let mut problems = Vec::new();
        let mut beats = 0;
        for beat in timeline
            .beats
            .iter()
            .filter(|b| b.kind == lab::shot::SceneType::ThreeD)
        {
            let frame = beat.start_frame + beat.frames / 2;
            let state = timeline.state_at(frame);
            let mut req = request(&state, &timeline);
            req.chrome = lab::ui::Chrome::Recording {
                timeline: &timeline,
                frame,
            };
            req.chapter_number = beat.chapter;
            let mut r = renderer.render_frame(req, None).report;
            // A listing fits in the block style too.
            if state.panel == lab::shot::PanelMode::Code {
                let mut req = request(&state, &timeline);
                req.chrome = lab::ui::Chrome::Recording {
                    timeline: &timeline,
                    frame,
                };
                req.chapter_number = beat.chapter;
                r.code_overflow +=
                    lab::pseudocode::with_style(lab::pseudocode::Style::Blocks, || {
                        renderer.render_frame(req, None).report.code_overflow
                    });
            }
            beats += 1;
            if r.min_text_pt < lab::ui::MIN_TEXT_PT
                || r.label_overlaps > 0
                || r.labels_outside > 0
                || r.code_overflow > 0
                || r.readout_overflow > 0
                || r.formula_scale.is_some_and(|s| s < 1.0)
            {
                problems.push(json!({"beat": beat.id, "frame": frame, "minTextPt": r.min_text_pt, "labelOverlaps": r.label_overlaps, "labelsOutside": r.labels_outside, "codeOverflow": r.code_overflow, "readoutOverflow": r.readout_overflow}));
            }
        }
        report.check("every scene beat of the timeline: text >= 24 px, labels inside and apart, listings and readouts fit", problems.is_empty() && beats > 0, json!({"timeline": path, "sceneBeats": beats, "problems": problems}));
    }
    Ok(())
}

/// A nearby predecessor must not change either the relit cells or the final pixels of a still.
fn check_still_identity(
    report: &mut Report,
    renderer: &mut lab::renderer::Renderer,
    still: &lab::shot::Timeline,
) {
    use lab::readback::{read_rgba, readback_buffer};

    let state = shot::for_demo(Demo::Room);
    let mut predecessor = state.clone();
    predecessor.camera.target[0] += 0.125;
    let size = [still.width, still.height];
    let buffer = readback_buffer(&renderer.gpu.device, size[0], size[1]);
    let capture = |renderer: &mut lab::renderer::Renderer| {
        renderer.render_frame(request(&state, still), Some(&buffer));
        let pixels = read_rgba(&renderer.gpu.device, &renderer.gpu.queue, &buffer, size);
        let (light, _) = renderer
            .read_program("lightData", 0)
            .expect("cascade 0 light");
        (pixels, light)
    };
    let (first, first_light) = capture(renderer);
    renderer.render_frame(request(&predecessor, still), None);
    let (second, second_light) = capture(renderer);
    report.check(
        "standalone still: identical pixels and cascade 0 light after a different predecessor",
        first == second && first_light == second_light,
        json!({"pixels_match": first == second, "light_match": first_light == second_light}),
    );
}

/// Points on the room's surfaces (floor, walls, sphere top), near and far from cascade 0's edge: the screen
/// pass's WGSL against screen.rs.
fn check_screen_samples(report: &mut Report, renderer: &mut lab::renderer::Renderer) -> Result<()> {
    let converged = sim::converged();
    let inputs = sim::screen_inputs(converged);
    // Points on the room's surfaces (floor, walls, sphere top), near and far from cascade 0's edge.
    let mut cases: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::new();
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 40) as f32 / (1u64 << 24) as f32
    };
    for k in 0..64 {
        // The cases take turns: the floor, a wall, the sphere's top, near and far.
        let (p, n) = match k % 4 {
            0 => (
                Vec3::new(next() * 5.8 - 2.9, 0.0, next() * 5.8 - 2.9),
                Vec3::Y,
            ),
            1 => (Vec3::new(-3.0, next() * 2.9, next() * 5.8 - 2.9), Vec3::X),
            2 => (Vec3::new(next() * 5.8 - 2.9, next() * 2.9, -3.0), Vec3::Z),
            _ => (
                Vec3::new(
                    next() * 30.0 - 15.0,
                    next() * 12.0 - 2.0,
                    next() * 30.0 - 15.0,
                ),
                Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalize(),
            ),
        };
        let v = (Vec3::new(0.0, 1.6, 4.0) - p).normalize();
        let r = (-v) - 2.0 * (-v).dot(n) * n;
        cases.push((p - super::super::demos::ORIGIN, n, r, next()));
    }
    let tests: Vec<[f32; 4]> = cases
        .iter()
        .flat_map(|&(p, n, r, rough)| {
            [
                p.extend(rough).to_array(),
                n.extend(0.0).to_array(),
                r.extend(0.0).to_array(),
            ]
        })
        .collect();
    let words = renderer.run_shading_verify(
        "sdfgiProcessTests",
        cases.len() as u32,
        &tests,
        8 * cases.len(),
    );
    let mut worst = 0.0f32;
    let mut worst_case = 0;
    for (k, &(p, n, r, rough)) in cases.iter().enumerate() {
        // Each case's ambient and reflection on the CPU, against the GPU's eight words.
        let cpu = screen::process(&inputs, p, n, r, rough);
        let gpu_vals: Vec<f32> = (0..8).map(|i| f32::from_bits(words[k * 8 + i])).collect();
        let cpu_vals = [
            cpu.ambient.x,
            cpu.ambient.y,
            cpu.ambient.z,
            cpu.ambient.w,
            cpu.reflection.x,
            cpu.reflection.y,
            cpu.reflection.z,
            cpu.reflection.w,
        ];
        let d = gpu_vals
            .iter()
            .zip(cpu_vals.iter())
            .map(|(g, c)| (g - c).abs() / c.abs().max(1e-3))
            .fold(0.0, f32::max);
        if d > worst {
            worst = d;
            worst_case = k;
        }
    }
    report.check("screen pass: the WGSL port of sdfgi_process matches screen.rs (ambient and reflection, rgba)", worst < 1e-3, json!({"cases": cases.len(), "worstRelative": worst, "worstCase": worst_case}));
    Ok(())
}

/// The light pass: lights at cells of cascade 0, with the shadow march in cascade 0 alone, the WGSL against
/// light.rs.
fn check_light_pass(report: &mut Report, renderer: &mut lab::renderer::Renderer) -> Result<()> {
    let converged = sim::converged();
    let settings = Settings::default();
    // The light pass: lights at cells of cascade 0, with the shadow march in cascade 0 alone.
    let one = Cascades {
        settings: converged.cascades.settings,
        cascades: vec![converged.cascades.cascades[0]],
    };
    let field = light::Field {
        cascades: &one,
        sdf: vec![converged.data[0].stored.sdf.as_slice()],
    };
    let offset = field.offset(0);
    let to_cell = field.to_cell(0);
    let panel = sim::panel_light(&lab::scene::Scene::study_room(), settings.y_mult());
    let omni = light::Light {
        kind: light::LIGHT_TYPE_OMNI,
        color: Vec3::ONE,
        energy: 1.0,
        direction: Vec3::NEG_Y,
        position: Vec3::new(1.0, 2.0 * 1.5, 0.5),
        attenuation: 1.0,
        radius: 5.0,
        cos_spot_angle: 0.0,
        inv_spot_attenuation: 1.0,
        area_width: Vec3::ZERO,
        area_height: Vec3::ZERO,
    };
    let spot = light::Light {
        kind: light::LIGHT_TYPE_SPOT,
        cos_spot_angle: 45f32.to_radians().cos(),
        position: Vec3::new(-1.5, 2.5 * 1.5, -1.0),
        ..omni
    };
    let sun = light::Light {
        kind: light::LIGHT_TYPE_DIRECTIONAL,
        direction: Vec3::new(0.3, -0.8, 0.2).normalize(),
        ..omni
    };
    let cells: Vec<voxels::SolidCell> = converged.data[0]
        .stored
        .cells
        .iter()
        .step_by(converged.data[0].stored.cells.len() / 64 + 1)
        .copied()
        .collect();
    let mut tests = Vec::new();
    let mut cases = Vec::new();
    for (k, cell) in cells.iter().enumerate() {
        // Each cell takes a light type in turn: the panel, an omni, a spot, the sun.
        let l = [panel, omni, spot, sun][k % 4];
        let position = (cell.cell().as_vec3() + Vec3::splat(0.5)) / to_cell + offset;
        tests.extend([
            position.extend(l.kind as f32).to_array(),
            l.position.extend(l.radius).to_array(),
            l.direction.extend(l.attenuation).to_array(),
            l.area_width.extend(l.inv_spot_attenuation).to_array(),
            l.area_height.extend(l.cos_spot_angle).to_array(),
            offset.extend(to_cell).to_array(),
            [0.0; 4],
        ]);
        cases.push((position, l));
    }
    let words = renderer.run_shading_verify(
        "sdfgiLightTests",
        cases.len() as u32,
        &tests,
        8 * cases.len(),
    );
    let (mut worst_att, mut hit_mismatch, mut capped) = (0.0f32, 0, 0);
    let mut worst_light = json!(null);
    for (k, (position, l)) in cases.iter().enumerate() {
        // The GPU's attenuation, whether the light reaches the cell, and whether its shadow ray hit.
        let gpu_att = f32::from_bits(words[k * 8]);
        let gpu_valid = words[k * 8 + 5] != 0;
        let gpu_hit = words[k * 8 + 6] != 0;
        capped += (words[k * 8 + 7] >= 4096) as usize;
        let cpu = light::light_at(l, *position);
        let cpu_att = cpu.map(|c| c.2).unwrap_or(0.0);
        if cpu.is_some() != gpu_valid {
            // One side lights the cell and the other does not.
            hit_mismatch += 1;
            continue;
        }
        if !gpu_valid {
            continue;
        }
        let d = (gpu_att - cpu_att).abs() / cpu_att.abs().max(1e-3);
        if d > worst_att {
            worst_att = d;
            worst_light = json!({"kind": l.kind, "position": position.to_array(), "gpu": gpu_att, "cpu": cpu_att, "gpuDirection": [f32::from_bits(words[k * 8 + 1]), f32::from_bits(words[k * 8 + 2]), f32::from_bits(words[k * 8 + 3])], "gpuDistance": f32::from_bits(words[k * 8 + 4])});
        }
        if let Some((dir, dist, _)) = cpu {
            let cpu_hit = light::shadow_ray(&field, 0, *position, dir, dist, None);
            hit_mismatch += (cpu_hit != gpu_hit) as usize;
        }
    }
    report.check("light pass: the WGSL port's attenuation (omni, spot, directional, area LTC) and shadow march match light.rs", worst_att < 1e-3 && hit_mismatch <= 1 && capped == 0, json!({"cases": cases.len(), "worstAttenuationRelative": worst_att, "worst": worst_light, "visibilityMismatches": hit_mismatch, "capped": capped}));

    Ok(())
}

/// The probe rays: directions, the hash's rotation, and the march in cascade 0, the WGSL against probes.rs.
fn check_probe_rays(report: &mut Report, renderer: &mut lab::renderer::Renderer) -> Result<()> {
    let converged = sim::converged();
    // Cascade 0 alone, as the light pass marches it.
    let one = Cascades {
        settings: converged.cascades.settings,
        cascades: vec![converged.cascades.cascades[0]],
    };
    let field = light::Field {
        cascades: &one,
        sdf: vec![converged.data[0].stored.sdf.as_slice()],
    };
    let offset = field.offset(0);
    let to_cell = field.to_cell(0);
    // The probe rays: directions, the hash's rotation, and the march in cascade 0.
    let integrate = converged.integrate;
    let world_offset = converged.cascades.cascades[0].position / 8;
    let mut tests = Vec::new();
    let mut cases = Vec::new();
    for k in 0..96u32 {
        // Spread probes and history slots, each with the ray offset its world position hashes to.
        let probe = probes::probe_of(((k * 2654435761) % probes::PROBES as u32) as usize);
        let index = (k * 7) % (integrate.history_size * integrate.ray_count);
        let cpu_offset = probes::ray_offset(world_offset + probe);
        let pos = probes::probe_position(&field, 0, probe);
        tests.extend([
            pos.extend(index as f32).to_array(),
            offset.extend(to_cell).to_array(),
            [
                cpu_offset,
                (integrate.history_size * integrate.ray_count) as f32,
                integrate.y_mult,
                integrate.ray_bias,
            ],
            (world_offset + probe).as_vec3().extend(0.0).to_array(),
        ]);
        cases.push((pos, index, cpu_offset, probe));
    }
    let words = renderer.run_shading_verify(
        "sdfgiProbeTests",
        cases.len() as u32,
        &tests,
        8 * cases.len(),
    );
    let (mut worst_dir, mut worst_advance, mut hit_mismatch, mut worst_hash, mut capped) =
        (0.0f32, 0.0f32, 0, 0.0f32, 0);
    for (k, &(pos, index, cpu_offset, _)) in cases.iter().enumerate() {
        // The CPU's ray for the same slot and offset, marched in cascade 0.
        let mut dir = probes::vogel(
            index,
            integrate.history_size * integrate.ray_count,
            cpu_offset,
        );
        dir.y *= integrate.y_mult;
        dir = dir.normalize();
        let gpu_dir = Vec3::new(
            f32::from_bits(words[k * 8]),
            f32::from_bits(words[k * 8 + 1]),
            f32::from_bits(words[k * 8 + 2]),
        );
        worst_dir = worst_dir.max((gpu_dir - dir).abs().max_element());
        let start = pos + dir / dir.abs().max_element() * integrate.ray_bias / to_cell;
        let m = probes::march_cascade(
            &converged.data[0].stored.sdf,
            (start - offset) * to_cell,
            dir,
        );
        let gpu_hit = words[k * 8 + 3] != 0;
        capped += (words[k * 8 + 4] >= 4096 || m.steps >= 4096) as usize;
        if gpu_hit != m.hit {
            // One side hit a surface and the other did not.
            hit_mismatch += 1;
        } else if m.hit {
            // Both hit: how far apart they stopped.
            worst_advance = worst_advance.max((f32::from_bits(words[k * 8 + 5]) - m.advance).abs());
        }
        worst_hash = worst_hash.max((f32::from_bits(words[k * 8 + 6]) - cpu_offset).abs());
    }
    report.check("probe rays: the WGSL port's Vogel directions and march match probes.rs (the same rotation given)", worst_dir < 2e-4 && hit_mismatch <= 1 && worst_advance < 0.05 && capped == 0, json!({"cases": cases.len(), "worstDirection": worst_dir, "hitMismatches": hit_mismatch, "worstAdvanceCells": worst_advance, "capped": capped}));
    report.check("probe rays: the GPU's and the CPU's hashf3 rotation (sin of a large argument) recorded", true, json!({"worstDifference": worst_hash, "note": "hashf3 takes sin of arguments near 1e7; the shader's result depends on the GPU's sin precision"}));

    Ok(())
}

/// STORE: SH means to the octahedral texels and their E5B9G9R9 words, the WGSL against probes.rs.
fn check_store(report: &mut Report, renderer: &mut lab::renderer::Renderer) -> Result<()> {
    let converged = sim::converged();
    // STORE: SH means to the octahedral texels and their E5B9G9R9 words.
    let mut tests = Vec::new();
    let mut cases = Vec::new();
    for k in 0..36usize {
        // Spread probes of the converged world, each with one of the tile's 36 texels.
        let p = (k * 97) % probes::PROBES;
        let mean = converged.history[0].mean(p);
        let local = glam::IVec2::new((k % 6) as i32, (k / 6) as i32);
        tests.extend(mean.iter().map(|m| m.extend(0.0).to_array()));
        tests.push([local.x as f32, local.y as f32, 0.0, 0.0]);
        cases.push((mean, local));
    }
    let words = renderer.run_shading_verify(
        "sdfgiStoreTests",
        cases.len() as u32,
        &tests,
        8 * cases.len(),
    );
    let (mut worst, mut word_mismatch) = (0.0f32, 0);
    for (k, (mean, local)) in cases.iter().enumerate() {
        // The CPU's irradiance and radiance at the texel, against the GPU's floats.
        let (irr, rad) = probes::store_texel(mean, *local);
        for (i, v) in [irr.x, irr.y, irr.z, rad.x, rad.y, rad.z]
            .iter()
            .enumerate()
        {
            worst = worst.max((f32::from_bits(words[k * 8 + i]) - v).abs() / v.abs().max(1e-3));
        }
        word_mismatch += (words[k * 8 + 6] != light::encode_e5b9g9r9(irr)) as usize
            + (words[k * 8 + 7] != light::encode_e5b9g9r9(rad)) as usize;
    }
    report.check(
        "STORE: the WGSL port's octahedral texels and E5B9G9R9 words match probes.rs",
        worst < 1e-4 && word_mismatch <= 2,
        json!({"cases": cases.len(), "worstRelative": worst, "wordMismatches": word_mismatch}),
    );

    Ok(())
}

/// The GPU voxelizer against the CPU's rasterizer of the same meshes: cascade 3's render images (the last the
/// working images hold), which cells are solid and their facing bits, cell for cell, their albedo too but where two
/// objects' fragments meet (the GPU writes them in its own order, the last one winning, as in Godot); and cascade
/// 0's STORE list, each solid cell's position and its albedo with its facing bits, sorted.
/// How two sorted lists of solid cells (position, albedo with facing bits) differ: the cells in one list only, and of
/// the cells in both, those whose albedo differs and those whose facing bits do.
fn cascade0_differ(gpu: &[[u32; 2]], cpu: &[[u32; 2]]) -> [usize; 3] {
    let map = |l: &[[u32; 2]]| {
        l.iter()
            .map(|c| (c[0], c[1]))
            .collect::<std::collections::HashMap<u32, u32>>()
    };
    let (g, c) = (map(gpu), map(cpu));
    let only = g.keys().filter(|k| !c.contains_key(k)).count()
        + c.keys().filter(|k| !g.contains_key(k)).count();
    let both: Vec<(u32, u32)> = g
        .iter()
        .filter_map(|(k, a)| c.get(k).map(|b| (*a, *b)))
        .collect();
    let albedo = both
        .iter()
        .filter(|(a, b)| (a & 0x7FFF) != (b & 0x7FFF))
        .count();
    let facing = both.iter().filter(|(a, b)| (a >> 15) != (b >> 15)).count();
    [only, albedo, facing]
}

fn voxelizer_cells(
    report: &mut Report,
    renderer: &lab::renderer::Renderer,
    gpu: &voxels::RenderVoxels,
    world: &sim::World,
    gpu_total: usize,
) {
    let (cpu, cpu_cells) = (&world.data[3].voxels, &world.data[0].stored.cells);
    // Cascade 0's STORE list on both sides, each cell's position and albedo with its facing bits, sorted.
    let list = renderer
        .read_program("solidCells", 0)
        .expect("cascade 0's list")
        .0;
    let mut gpu0: Vec<[u32; 2]> = list
        .chunks(16)
        .take(gpu_total)
        .map(|c| [0, 4].map(|o| u32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]])))
        .collect();
    let mut cpu0: Vec<[u32; 2]> = cpu_cells.iter().map(|c| [c.position, c.albedo]).collect();
    gpu0.sort_unstable();
    cpu0.sort_unstable();
    let (gpu0, cpu0) = (&gpu0[..], &cpu0[..]);
    let differ = |f: &dyn Fn(usize) -> bool| (0..cpu.albedo.len()).filter(|&i| f(i)).count();
    let solid = differ(&|i| (gpu.albedo[i] & 1) != (cpu.albedo[i] & 1));
    let facing = differ(&|i| gpu.facing[i] != cpu.facing[i]);
    let albedo = differ(&|i| gpu.albedo[i] != cpu.albedo[i]);
    let cells = differ(&|i| cpu.albedo[i] & 1 == 1);
    let [only0, albedo0, facing0] = cascade0_differ(gpu0, cpu0);
    report.check(
        "GPU voxelizer: cascade 3's solid cells and facing bits as the CPU's rasterizer of the same meshes gives them, its albedo but where objects meet; cascade 0's solid cells, albedo, and facing too",
        solid == 0 && facing == 0 && albedo * 100 <= cells && gpu0.len() == cpu0.len() && only0 == 0 && facing0 == 0 && albedo0 * 100 <= cpu0.len(),
        json!({"solid_cells": cells, "solid_differ": solid, "facing_differ": facing, "albedo_differ": albedo,
               "cascade0_cells": [gpu0.len(), cpu0.len()], "cascade0_only_one": only0, "cascade0_albedo_differ": albedo0, "cascade0_facing_differ": facing0}),
    );
}

/// The GPU passes (gpu.rs, Godot's own passes ported) against their CPU
/// mirrors at the same camera: cascade 0's solid cells and distance field
/// after the voxelizer, the jump flood, and STORE; and its probes'
/// irradiance after both have converged for the same frames.
fn gpu_passes(report: &mut Report, renderer: &lab::renderer::Renderer) {
    let state = shot::for_demo(Demo::Room);
    let camera = state.camera.eye();
    let objects = sim::voxelized_objects(&lab::scene::Scene::study_room().records());
    let Some((counts, _)) = renderer.read_program("dispatchStorage", 0) else {
        report.check(
            "GPU passes: the program's resources can be read back",
            false,
            json!({}),
        );
        return;
    };
    let words: Vec<u32> = counts
        .chunks(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let mut world = sim::World::new(&objects, Settings::default(), camera);
    let cpu_cells = world.data[0].stored.cells.len() as f64;
    let gpu_cells = words[3] as f64;
    report.check(
        "GPU STORE: cascade 0's solid cells as the CPU voxelizer counts them (within 5 %), and the indirect dispatch sized ceil(total / 64)",
        (gpu_cells - cpu_cells).abs() <= 0.05 * cpu_cells && words[0] == words[3].div_ceil(64) && words[1] == 1 && words[2] == 1,
        json!({"gpu": words, "cpu_cells": cpu_cells}),
    );
    let (sdf, size) = renderer.read_program("sdf", 0).expect("the distance field");
    let cpu = &world.data[0].stored.sdf;
    let same = sdf.iter().zip(cpu.iter()).filter(|(a, b)| a == b).count() as f64 / cpu.len() as f64;
    let near = sdf
        .iter()
        .zip(cpu.iter())
        .filter(|(a, b)| (**a as i32 - **b as i32).abs() <= 1)
        .count() as f64
        / cpu.len() as f64;
    report.check("GPU voxelizer and jump flood: cascade 0's distance bytes as the CPU's give them, each within one step (the GPU's float-to-UNORM rounding of d / 255)", size == [128, 128, 128] && near == 1.0, json!({"identical": same, "within_one": near}));
    // The jump flood and STORE alone: the CPU's on the GPU's own voxels. The working images
    // still hold the last cascade built (3), so its field and list must be the GPU's exactly.
    let read = |name: &str| renderer.read_program(name, 0).expect("a working image").0;
    let u32s = |b: Vec<u8>| -> Vec<u32> {
        b.chunks(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()
    };
    let albedo: Vec<u16> = u32s(read("renderAlbedo"))
        .into_iter()
        .map(|word| word as u16)
        .collect();
    let voxels = voxels::RenderVoxels {
        albedo,
        facing: u32s(read("renderGeomFacing")),
        emission: u32s(read("renderEmission")),
        emission_aniso: u32s(read("renderEmissionAniso")),
    };
    voxelizer_cells(report, renderer, &voxels, &world, words[3] as usize);
    let stored = voxels::store(&voxels, &voxels::jump_flood(&voxels).seeds);
    let (gpu_sdf, _) = renderer.read_program("sdf", 3).expect("cascade 3's field");
    let differing = gpu_sdf
        .iter()
        .zip(&stored.sdf)
        .filter(|(a, b)| a != b)
        .count();
    let mut by_size = std::collections::BTreeMap::new();
    let mut examples = Vec::new();
    for (k, (a, b)) in gpu_sdf.iter().zip(&stored.sdf).enumerate() {
        if a != b {
            // Count the mismatches by how far apart the bytes are, and keep the first few.
            *by_size
                .entry((*a as i32 - *b as i32).to_string())
                .or_insert(0u32) += 1;
            if examples.len() < 6 {
                examples.push(
                    json!({"cell": [k % 128, (k / 128) % 128, k / 16384], "gpu": a, "cpu": b}),
                );
            }
        }
    }
    let (counts3, _) = renderer
        .read_program("dispatchStorage", 3)
        .expect("cascade 3's counters");
    let total3 = u32s(counts3)[3] as usize;
    let (list, _) = renderer
        .read_program("solidCells", 3)
        .expect("cascade 3's list");
    let mut gpu_list: Vec<[u32; 4]> = u32s(list)
        .chunks(4)
        .take(total3)
        .map(|c| [c[0], c[1], c[2], c[3]])
        .collect();
    let mut cpu_list: Vec<[u32; 4]> = stored
        .cells
        .iter()
        .map(|c| [c.position, c.albedo, c.light, c.light_aniso])
        .collect();
    // The list's order is the order the groups won the atomic: compare it sorted.
    gpu_list.sort_unstable();
    cpu_list.sort_unstable();
    report.check(
        "GPU jump flood and STORE on the GPU's own voxels: cascade 3's solid-cell records exactly the CPU mirror's (the list in any order), its distance bytes too but for the GPU's float-to-UNORM rounding of d / 255 (one level, below)",
        by_size.keys().all(|k| k == "-1" || k == "1") && gpu_list == cpu_list,
        json!({"differing_bytes": differing, "by_difference": by_size, "examples": examples, "gpu_cells": gpu_list.len(), "cpu_cells": cpu_list.len(), "differing_records": gpu_list.iter().zip(&cpu_list).filter(|(a, b)| a != b).count()}),
    );
    check_probe_maps(report, renderer, &mut world);
}

/// The probes: the GPU's and the CPU's both converge for the same frames, with the room's light and sky;
/// cascade 0's irradiance maps compared.
fn check_probe_maps(
    report: &mut Report,
    renderer: &lab::renderer::Renderer,
    world: &mut sim::World,
) {
    // The probes: both converge for the same frames, with the room's light and sky.
    let scene = lab::scene::Scene::study_room();
    let panel = sim::panel_light(&scene, world.cascades.settings.y_mult());
    let lights: Vec<Vec<light::Light>> = (0..world.cascades.cascades.len())
        .map(|_| vec![panel])
        .collect();
    let lighting = scene.lighting;
    let sky = move |d: Vec3| lab::scene::environment_radiance(&lighting, d);
    for _ in 0..super::super::gpu::CONVERGED_FRAMES {
        world.step_sky(&lights, &sky, None);
    }
    let (maps, _) = renderer
        .read_program("lightprobeData", 0)
        .expect("the probe maps");
    let layer = (probes::MAP_WIDTH * probes::MAP_HEIGHT) as usize;
    let gpu_words: Vec<u32> = maps[..layer * 4]
        .chunks(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let (mut sum_gpu, mut sum_cpu, mut diff) = (0.0f64, 0.0f64, 0.0f64);
    for (g, c) in gpu_words.iter().zip(&world.maps[0].irradiance) {
        // The two irradiance maps, compared through the sums of their texels' lengths.
        let (g, c) = (light::decode_e5b9g9r9(*g), light::decode_e5b9g9r9(*c));
        sum_gpu += g.length() as f64;
        sum_cpu += c.length() as f64;
        diff += (g - c).length() as f64;
    }
    let relative = diff / sum_cpu.max(1e-9);
    report.check(
        "GPU probes: cascade 0's irradiance map as the CPU's after converging for the same frames (mean difference under 10 % of the mean)",
        sum_cpu > 0.0 && relative < 0.10,
        json!({"gpu_total": sum_gpu, "cpu_total": sum_cpu, "relative_difference": relative}),
    );
}
