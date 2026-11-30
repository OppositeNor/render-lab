//! Section 9: the WGSL ports against the CPU on the GPU.

use super::*;

/// Section 9: the WGSL ports against the CPU, the scripts, and the timeline's beats.
pub(super) fn check_gpu(
    report: &mut Report,
    rng: &mut Rng,
    options: &lab::investigation::SelftestOptions,
) -> Result<()> {
    check_cost_numbers(report);
    let gpu = lab::gpu::Gpu::new(lab::gpu::instance(None), None)?;
    let statics = lab::frame::Statics::prepare(lab::scene::SceneId::STUDY_ROOM)?;
    let mut renderer = lab::renderer::Renderer::new(gpu, statics, 640, 360)?;
    let still = still_timeline(640, 360);
    renderer.render_frame(request(&shot::for_demo(Demo::Room), &still), None);
    check_scripts(report, &mut renderer)?;
    check_scene_click(report, &mut renderer);
    let gpu_texture = light_on_gpu(report, &mut renderer);
    check_sampler(report, rng, &mut renderer, &gpu_texture);
    check_screen_pass(report, rng, &mut renderer, &gpu_texture);
    check_light_pass(report, &mut renderer);
    check_bounce(report, &mut renderer, &gpu_texture);
    check_moved_light(report, &mut renderer);
    check_dynamic_gpu(report, &mut renderer);
    check_floor_click(report)?;
    check_beats(report, &mut renderer, options)?;
    Ok(())
}

/// The light passes on the GPU against light.rs, every texel of every mip; the texture the GPU wrote.
fn light_on_gpu(
    report: &mut Report,
    renderer: &mut lab::renderer::Renderer,
) -> storage::LightTexture {
    let w = world::world();
    let probe = &w.probe;
    let lit = world::lit_for(&LightSettings::default());
    // The light passes on the GPU (update.rs) against light.rs: every texel of every mip.
    let mut gpu_texture = lit.texture.clone();
    let mut worst = 0u8;
    let mut differing = 0usize;
    let mut texels = 0usize;
    let mut sizes = true;
    for mip in 0..probe.mip_count() {
        // Each mip read back: its size, and how far each texel is from the CPU's byte.
        let Some((bytes, size)) = renderer.read_program_mip("voxelgiLight", 0, mip as u32) else {
            sizes = false;
            break;
        };
        let cpu = &lit.texture.mips[mip];
        let s = probe.mip_size(mip);
        sizes &= size == [s.x as u32, s.y as u32, s.z as u32] && bytes.len() == cpu.len() * 4;
        gpu_texture.mips[mip] = bytes.as_chunks::<4>().0.to_vec();
        for (g, c) in bytes.as_chunks::<4>().0.iter().zip(cpu) {
            let d = g
                .iter()
                .zip(c)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap_or(0);
            worst = worst.max(d);
            differing += (d > 0) as usize;
            texels += 1;
        }
    }
    report.check(
        "light passes on the GPU (MODE_COMPUTE_LIGHT, SECOND_BOUNCE, UPDATE_MIPMAPS, WRITE_TEXTURE) write the texture light.rs computes, every mip",
        // Float sums in another order round a texel one step the other way, now and then.
        sizes && worst <= 1 && differing * 50 <= texels,
        json!({"texels": texels, "differing": differing, "worstStep": worst}),
    );
    gpu_texture
}

/// The light texture the GPU holds after a frame of `state`, every mip, as light.rs keeps it.
fn read_light_texture(
    renderer: &mut lab::renderer::Renderer,
    state: &lab::shot::ShotState,
    like: &storage::LightTexture,
) -> Option<storage::LightTexture> {
    renderer.render_frame(request(state, &still_timeline(640, 360)), None);
    let mut texture = like.clone();
    for (mip, m) in texture.mips.iter_mut().enumerate() {
        // Each mip read back whole, four bytes a texel.
        let (bytes, _) = renderer.read_program_mip("voxelgiLight", 0, mip as u32)?;
        *m = bytes.as_chunks::<4>().0.to_vec();
    }
    Some(texture)
}

/// How two textures differ: texels over one 8-bit step apart, the most steps apart, and the texels compared.
fn texture_difference(a: &storage::LightTexture, b: &storage::LightTexture) -> (usize, u8, usize) {
    let (mut differing, mut worst, mut texels) = (0, 0u8, 0);
    for (ma, mb) in a.mips.iter().zip(&b.mips) {
        for (ta, tb) in ma.iter().zip(mb) {
            // The texel's largest channel difference.
            let d = ta
                .iter()
                .zip(tb)
                .map(|(x, y)| x.abs_diff(*y))
                .max()
                .unwrap_or(0);
            worst = worst.max(d);
            differing += (d > 1) as usize;
            texels += 1;
        }
    }
    (differing, worst, texels)
}

/// The extra omni light turned on: the plan sees the light cache change, uploads the lights, and the GPU's light
/// passes relight every cell, as light.rs does with the panel and the omni light.
fn check_moved_light(report: &mut Report, renderer: &mut lab::renderer::Renderer) {
    let w = world::world();
    let mut state = shot::for_demo(Demo::Room);
    state.set("extraLight", 1.0);
    let lights = super::super::demos::shot_lights(&state, w);
    let cpu = light::update(
        &w.probe,
        &world::params(&w.probe, &LightSettings::default()),
        &lights,
        true,
    );
    let Some(gpu) = read_light_texture(renderer, &state, &cpu.texture) else {
        report.check(
            "a moved or added light relights the cells on the GPU",
            false,
            json!({"read": false}),
        );
        return;
    };
    let (differing, worst, texels) = texture_difference(&gpu, &cpu.texture);
    let base = world::lit_for(&LightSettings::default());
    let (relit, _, _) = texture_difference(&gpu, &base.texture);
    report.check(
        "a light added (the omni light) changes the light cache: the GPU's light passes relight the cells, as light.rs does with both lights (within one 8-bit step but for rounding)",
        worst <= 2 && differing * 50 <= texels && relit > 0,
        json!({"texels": texels, "differing": differing, "worstStep": worst, "texelsChangedFromPanelOnly": relit}),
    );
}

/// The dynamic teapot on the GPU (dynamic_gpu.rs): the room without it lit, its six views drawn, lit, shrunk,
/// and plotted, against dynamic.rs's plot (which casts a ray through each texel's column instead of drawing).
fn check_dynamic_gpu(report: &mut Report, renderer: &mut lab::renderer::Renderer) {
    let state = shot::for_demo(Demo::Dynamic);
    let plot = world::dynamic_plot(0.0);
    let base = world::dynamic_lit();
    let Some(gpu) = read_light_texture(renderer, &state, &plot.texture) else {
        report.check(
            "the dynamic teapot is plotted on the GPU",
            false,
            json!({"read": false}),
        );
        return;
    };
    let (differing, worst, texels) = texture_difference(&gpu, &plot.texture);
    let (gpu_changed, _, _) = texture_difference(&gpu, &base.texture);
    let (cpu_changed, _, _) = texture_difference(&plot.texture, &base.texture);
    let mut by_mip = Vec::new();
    for mip in 0..gpu.mips.len() {
        // Each mip's texels the plot changed, on the GPU and on the CPU, and how many disagree.
        let one = |t: &storage::LightTexture| storage::LightTexture {
            mips: vec![t.mips[mip].clone()],
            ..t.clone()
        };
        let (d, wst, _) = texture_difference(&one(&gpu), &one(&plot.texture));
        let (g, _, _) = texture_difference(&one(&gpu), &one(&base.texture));
        let (c, _, _) = texture_difference(&one(&plot.texture), &one(&base.texture));
        by_mip.push(
            json!({"mip": mip, "gpuChanged": g, "cpuChanged": c, "differing": d, "worst": wst}),
        );
    }
    report.check(
        "the dynamic teapot on the GPU: drawn in six views, lit, shrunk, and plotted, it changes the light texture where dynamic.rs's plot does (all but 5 % of its texels within one 8-bit step)",
        gpu_changed > 0 && differing * 20 <= cpu_changed.max(1),
        json!({"texels": texels, "differing": differing, "worstStep": worst, "gpuChanged": gpu_changed, "cpuChanged": cpu_changed, "byMip": by_mip}),
    );
}

/// The 3D texture's sampler against storage.rs's sample_lod.
fn check_sampler(
    report: &mut Report,
    rng: &mut Rng,
    renderer: &mut lab::renderer::Renderer,
    gpu_texture: &storage::LightTexture,
) {
    let w = world::world();
    let probe = &w.probe;
    let lit = world::lit_for(&LightSettings::default());
    let params = world::params(probe, &LightSettings::default());
    // The 3D texture's sampler (trilinear, between mips, clamped) against storage.rs's sample_lod.
    let mut cases = Vec::new();
    for k in 0..64 {
        // Random points at random levels, then the points a bounce cone samples.
        cases.push([rng.next(), rng.next(), rng.next(), (k % 16) as f32 * 0.5]);
    }
    // And where a bounce cone samples: along +x from a leaf at the room's -x wall.
    let mut steps = Vec::new();
    light::bounce_cone(
        &lit.texture,
        &params,
        Vec3::new(3.5, 44.5, 92.5),
        Vec3::X,
        Some(&mut steps),
    );
    let cell_size = Vec3::ONE / probe.octree_size.as_vec3();
    for st in &steps {
        let uvw = (Vec3::new(3.5, 44.5, 92.5) + st.dist * Vec3::X) * cell_size;
        cases.push([uvw.x, uvw.y, uvw.z, st.lod]);
    }
    let words = renderer.run_shading_verify(
        "voxelgiSampleTests",
        cases.len() as u32,
        &cases,
        4 * cases.len(),
    );
    let mut worst = 0.0f32;
    let mut worst_at = json!(null);
    for (k, c) in cases.iter().enumerate() {
        let cpu = gpu_texture.sample_lod(Vec3::new(c[0], c[1], c[2]), c[3]);
        for i in 0..4 {
            let g = f32::from_bits(words[k * 4 + i]);
            if (g - cpu[i]).abs() > worst {
                worst = (g - cpu[i]).abs();
                worst_at = json!({"case": c, "component": i, "gpu": g, "cpu": cpu[i]});
            }
        }
    }
    report.check("the light texture's sampler matches storage.rs's sample_lod (trilinear, between mips, clamped to the edge)", worst < 3.0 / 255.0, json!({"cases": cases.len(), "worstAbsolute": worst, "worstAt": worst_at}));
}

/// The screen pass at points on the room's surfaces, both qualities, inside and outside.
fn check_screen_pass(
    report: &mut Report,
    rng: &mut Rng,
    renderer: &mut lab::renderer::Renderer,
    gpu_texture: &storage::LightTexture,
) {
    let w = world::world();
    let probe = &w.probe;
    // The screen pass at points on the room's surfaces, both qualities, inside and outside.
    let mut cases: Vec<(Vec3, Vec3, Vec3, f32, bool, bool)> = Vec::new();
    for k in 0..48 {
        // The cases take turns: the floor, the left wall, the back wall, and a random point and normal in the room.
        let (p, n) = match k % 4 {
            0 => (
                Vec3::new(rng.next() * 5.8 - 2.9, 0.0, rng.next() * 5.8 - 2.9),
                Vec3::Y,
            ),
            1 => (
                Vec3::new(-3.0, rng.next() * 2.9, rng.next() * 5.8 - 2.9),
                Vec3::X,
            ),
            2 => (
                Vec3::new(rng.next() * 5.8 - 2.9, rng.next() * 2.9, -3.0),
                Vec3::Z,
            ),
            _ => (
                Vec3::new(
                    rng.next() * 6.0 - 3.0,
                    rng.next() * 3.0,
                    rng.next() * 6.0 - 3.0,
                ),
                (Vec3::new(rng.next(), rng.next(), rng.next()) - Vec3::splat(0.5)).normalize(),
            ),
        };
        let view = (Vec3::new(0.0, 1.6, 4.0) - p).normalize();
        let r = lab::scene::reflect(-view, n);
        cases.push((p, n, r, rng.next(), k % 3 == 0, k % 5 != 0));
    }
    let tests: Vec<[f32; 4]> = cases
        .iter()
        .flat_map(|&(p, n, r, rough, high, blend)| {
            [
                p.extend(rough).to_array(),
                n.extend(high as u32 as f32).to_array(),
                r.extend(blend as u32 as f32).to_array(),
            ]
        })
        .collect();
    let words = renderer.run_shading_verify(
        "voxelgiProcessTests",
        cases.len() as u32,
        &tests,
        8 * cases.len(),
    );
    let mut worst = 0.0f32;
    let mut worst_at = json!(null);
    for (k, &(p, n, r, rough, high, blend)) in cases.iter().enumerate() {
        // Each case through cone.rs on the GPU's own texture, against the port's eight words.
        let inst = world::instance(probe, &LightSettings::default(), !blend);
        let (a, s) = cone::process(
            &inst,
            gpu_texture,
            &cone::Sample {
                position: p,
                normal: n,
                reflection: r,
                roughness: rough,
            },
            high,
            None,
        );
        let cpu = [a.x, a.y, a.z, a.w, s.x, s.y, s.z, s.w];
        for (i, c) in cpu.iter().enumerate() {
            let g = f32::from_bits(words[k * 8 + i]);
            if rel(g, *c) > worst {
                worst = rel(g, *c);
                worst_at = json!({"case": k, "component": i, "gpu": g, "cpu": c, "high": high, "rough": rough});
            }
        }
    }
    // The texture unit filters with fewer bits than f32 (its weights are fixed point): about 1 %.
    report.check("screen pass: the WGSL port of voxel_gi_compute matches cone.rs on the GPU's texture (ambient and reflection, rgba; Low and High; interior on and off; the texture unit's filtering within 2 %)", worst < 2e-2, json!({"cases": cases.len(), "worstRelative": worst, "worstAt": worst_at}));
}

/// The light pass: every light type at sampled leaves.
fn check_light_pass(report: &mut Report, renderer: &mut lab::renderer::Renderer) {
    let w = world::world();
    let probe = &w.probe;
    let leaves = probe.level_range(probe.leaf_level());
    let params = world::params(probe, &LightSettings::default());
    let omni = world::omni_light(probe, Vec3::new(0.9, 1.4, -0.4));
    // The light pass: every light type at sampled leaves.
    let lights = [
        w.lights[0],
        omni,
        light::Light {
            kind: light::LIGHT_TYPE_SPOT,
            cos_spot_angle: 40f32.to_radians().cos(),
            direction: Vec3::new(0.2, -1.0, 0.1).normalize(),
            ..omni
        },
        light::Light {
            kind: light::LIGHT_TYPE_DIRECTIONAL,
            direction: Vec3::new(0.3, -0.8, 0.2).normalize(),
            ..omni
        },
    ];
    let cells: Vec<usize> = leaves.clone().step_by(leaves.len() / 96 + 1).collect();
    let mut tests = Vec::new();
    for (k, &c) in cells.iter().enumerate() {
        // Each sampled leaf takes a light type in turn.
        let l = lights[k % 4];
        let d = probe.data[c];
        tests.extend([
            [l.kind as f32, l.energy, l.radius, l.attenuation],
            l.color.extend(l.cos_spot_angle).to_array(),
            l.position.extend(l.inv_spot_attenuation).to_array(),
            l.direction.extend(l.has_shadow as u32 as f32).to_array(),
            l.area_width.extend(params.cell_size).to_array(),
            l.area_height.extend(0.0).to_array(),
            (d.pos().as_vec3() + Vec3::splat(0.5))
                .extend(0.0)
                .to_array(),
            d.normal().extend(0.0).to_array(),
        ]);
    }
    let words = renderer.run_shading_verify(
        "voxelgiLightTests",
        cells.len() as u32,
        &tests,
        4 * cells.len(),
    );
    let mut worst = 0.0f32;
    let mut mismatched = 0;
    for (k, &c) in cells.iter().enumerate() {
        // The GPU's term for the same leaf and light, against light.rs's.
        let l = lights[k % 4];
        let d = probe.data[c];
        let pos = d.pos().as_vec3() + Vec3::splat(0.5);
        let n = d.normal();
        let cpu = if l.kind == light::LIGHT_TYPE_AREA {
            light::area_light(&params, &l, pos, n).unwrap_or(Vec3::ZERO)
        } else {
            light::light_at_pos(probe, &params, &l, pos, n, None)
                .map(|(li, dir)| {
                    if n.length() > 0.2 {
                        n.dot(-dir).max(0.0) * li
                    } else {
                        li
                    }
                })
                .unwrap_or(Vec3::ZERO)
        };
        let gpu = Vec3::new(
            f32::from_bits(words[k * 4]),
            f32::from_bits(words[k * 4 + 1]),
            f32::from_bits(words[k * 4 + 2]),
        );
        // The march samples the R8 field through the texture unit, whose filtering weights are coarser than the
        // CPU's exact trilinear: within 1 %.
        let d = (gpu - cpu).abs().max_element() / cpu.max_element().max(1e-3);
        if d > 1e-2 {
            mismatched += 1;
        }
        worst = worst.max(d);
    }
    // A shadow ray that grazes an edge can flip between float orders; allow one.
    report.check("light pass: the WGSL port of compute_light_at_pos (with raymarch through the R8 field's texture) and compute_area_light matches light.rs (area, omni, spot, directional; the texture unit's filtering within 1 %)", mismatched <= 1, json!({"cases": cells.len(), "mismatched": mismatched, "worstRelative": worst}));
}

/// The bounce's cone, from sampled leaves along their normals.
fn check_bounce(
    report: &mut Report,
    renderer: &mut lab::renderer::Renderer,
    gpu_texture: &storage::LightTexture,
) {
    let w = world::world();
    let probe = &w.probe;
    let leaves = probe.level_range(probe.leaf_level());
    let params = world::params(probe, &LightSettings::default());
    // The bounce's cone, from sampled leaves along their normals.
    let mut cases = Vec::new();
    for &c in leaves
        .clone()
        .step_by(leaves.len() / 48 + 1)
        .collect::<Vec<_>>()
        .iter()
    {
        let d = probe.data[c];
        let n = if d.normal().length() > 0.2 {
            d.normal()
        } else {
            Vec3::Y
        };
        cases.push((d.pos().as_vec3() + Vec3::splat(0.5), n));
    }
    let tests: Vec<[f32; 4]> = cases
        .iter()
        .flat_map(|(p, d)| [p.extend(0.0).to_array(), d.extend(0.0).to_array()])
        .collect();
    let words = renderer.run_shading_verify(
        "voxelgiBounceTests",
        cases.len() as u32,
        &tests,
        4 * cases.len(),
    );
    let mut worst = 0.0f32;
    let mut worst_at = json!(null);
    for (k, (p, d)) in cases.iter().enumerate() {
        // The CPU's bounce cone on the GPU's own texture, against the port's.
        let c = light::bounce_cone(gpu_texture, &params, *p, *d, None);
        for i in 0..4 {
            let g = f32::from_bits(words[k * 4 + i]);
            if rel(g, c[i]) > worst {
                worst = rel(g, c[i]);
                worst_at = json!({"case": k, "component": i, "gpu": g, "cpu": c[i], "p": p.to_array(), "d": d.to_array()});
            }
        }
    }
    report.check("second bounce: the WGSL port of its cone matches light.rs on the GPU's texture (the texture unit's filtering within 2 %)", worst < 2e-2, json!({"cases": cases.len(), "worstRelative": worst, "worstAt": worst_at}));
}
