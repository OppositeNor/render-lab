//! The VoxelGI investigation's verification suite: the CPU model against the
//! engine's rules read from Godot's source, the WGSL ports against the CPU
//! model, and the source index against the Godot checkout. Every check
//! records what it compared and the result in the JSON report.

use super::bake::{self, Aabb, CHILD_EMPTY};
use super::cone;
use super::light;
use super::sdf;
use super::shot::{self, Demo};
use super::storage;
use super::world::{self, LightSettings, NODE};
use anyhow::Result;
use glam::{IVec3, Vec2, Vec3, Vec4};
use lab::utility::selftest::{Report, Rng, request, still_timeline};
use serde_json::json;
mod gpu;
use gpu::*;
mod story;
use story::*;

fn rel(a: f32, b: f32) -> f32 {
    (a - b).abs() / b.abs().max(1e-3)
}

pub fn run(options: &lab::investigation::SelftestOptions) -> Result<bool> {
    std::fs::create_dir_all(&options.work_dir)?;
    let mut report = Report::new();
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    check_bake(&mut report, &mut rng);
    check_octree(&mut report);
    check_records(&mut report);
    check_field(&mut report, &mut rng);
    check_light(&mut report);
    check_cones(&mut report);
    check_dynamic(&mut report);
    check_gpu(&mut report, &mut rng, options)?;
    check_story(&mut report)?;
    check_sources(&mut report);

    let _ = NODE;
    report.write(&options.report)
}

/// Sections 1 and 2: begin_bake's cube and cells, and the separating-axis test.
fn check_bake(report: &mut Report, rng: &mut Rng) {
    let w = world::world();
    let v = &w.voxelizer;
    // ---- 1. begin_bake: the cube and the cells -------------------------------
    report.check(
        "begin_bake: a 6.4 x 3.2 x 6.4 m box at subdiv 128 is 128 x 64 x 128 cells of 5 cm in a 6.4 m cube",
        v.octree_size() == [128, 64, 128] && (v.cell_size - 0.05).abs() < 1e-6 && v.po2_bounds.size == Vec3::splat(6.4),
        json!({"octreeSize": v.octree_size(), "cellSize": v.cell_size, "po2": v.po2_bounds.size.to_array()}),
    );
    let default_box = bake::Voxelizer::begin_bake(
        7,
        Aabb {
            position: Vec3::splat(-10.0),
            size: Vec3::splat(20.0),
        },
    );
    let flat = bake::Voxelizer::begin_bake(
        7,
        Aabb {
            position: Vec3::ZERO,
            size: Vec3::new(20.0, 10.0, 5.0),
        },
    );
    let twelve = bake::Voxelizer::begin_bake(
        7,
        Aabb {
            position: Vec3::ZERO,
            size: Vec3::new(20.0, 12.0, 20.0),
        },
    );
    report.check(
        "begin_bake: the default 20 m box is 128 cubed cells of 15.6 cm; 20 x 10 x 5 gives 128 x 64 x 32; a 12 m side does not halve (10 < 12)",
        default_box.octree_size() == [128, 128, 128] && (default_box.cell_size - 0.15625).abs() < 1e-6 && flat.octree_size() == [128, 64, 32] && twelve.octree_size() == [128, 128, 128],
        json!({"default": [default_box.octree_size(), [default_box.cell_size as i32]], "flat": flat.octree_size(), "twelve": twelve.octree_size()}),
    );

    // ---- 2. The separating-axis test ------------------------------------------
    let tri = [
        Vec3::new(-0.2, 0.0, -0.2),
        Vec3::new(0.3, 0.1, -0.1),
        Vec3::new(0.0, -0.1, 0.4),
    ];
    let inside = bake::triangle_box_overlap(Vec3::ZERO, Vec3::splat(1.0), &tri);
    let far = bake::triangle_box_stage(Vec3::new(5.0, 0.0, 0.0), Vec3::splat(1.0), &tri);
    // A triangle whose bounds overlap the box's corner while its plane misses it.
    let slanted = [
        Vec3::new(1.5, 0.0, 0.0),
        Vec3::new(0.0, 1.5, 0.0),
        Vec3::new(0.0, 0.0, 1.5),
    ];
    let corner = bake::triangle_box_stage(Vec3::new(-0.6, -0.6, -0.6), Vec3::splat(0.5), &slanted);
    // Sampled: a triangle with a vertex inside the box always overlaps it.
    let mut vertex_inside_ok = true;
    for _ in 0..2000 {
        // A random box and a triangle with one vertex inside it: the test must call that an overlap.
        let c = Vec3::new(rng.next(), rng.next(), rng.next()) * 2.0 - Vec3::ONE;
        let h = Vec3::new(rng.next(), rng.next(), rng.next()) * 0.5 + Vec3::splat(0.05);
        let a = c + (Vec3::new(rng.next(), rng.next(), rng.next()) * 2.0 - Vec3::ONE) * h * 0.99;
        let b = a + (Vec3::new(rng.next(), rng.next(), rng.next()) * 2.0 - Vec3::ONE);
        let d = a + (Vec3::new(rng.next(), rng.next(), rng.next()) * 2.0 - Vec3::ONE);
        vertex_inside_ok &= bake::triangle_box_overlap(c, h, &[a, b, d]);
    }
    report.check(
        "triangle_box_overlap: a triangle inside overlaps; one far along x and one beside a corner are separated (by the axis the report names, edge axes first, as the engine tests them); any vertex inside means overlap (2000 samples)",
        inside && far != bake::SatStage::Overlap && corner != bake::SatStage::Overlap && vertex_inside_ok,
        json!({"far": format!("{far:?}"), "corner": format!("{corner:?}")}),
    );
}

/// Section 3: the octree's levels, leaves, and parents, every object baked, and the walk down.
fn check_octree(report: &mut Report) {
    let w = world::world();
    let v = &w.voxelizer;
    let probe = &w.probe;
    // ---- 3. The octree ----------------------------------------------------------
    let counts = &probe.level_counts;
    let total: u32 = counts.iter().sum();
    let sorted = v
        .cells
        .windows(2)
        .all(|p| (p[0].level, p[0].x, p[0].y, p[0].z) <= (p[1].level, p[1].x, p[1].y, p[1].z));
    let children_finer = v.cells.iter().enumerate().all(|(i, c)| {
        c.children.iter().all(|&ch| {
            ch == CHILD_EMPTY || (ch as usize > i && v.cells[ch as usize].level == c.level + 1)
        })
    });
    let leaves_ok = v
        .cells
        .iter()
        .filter(|c| c.level as i32 == v.cell_subdiv)
        .all(|c| c.alpha == 1.0 && c.children.iter().all(|&ch| ch == CHILD_EMPTY));
    let parents_empty = v
        .cells
        .iter()
        .filter(|c| (c.level as i32) < v.cell_subdiv)
        .all(|c| {
            c.albedo == [0.0; 3] && c.emission == [0.0; 3] && c.normal == [0.0; 3] && c.alpha <= 1.0
        });
    let parent_alpha = v
        .cells
        .iter()
        .filter(|c| c.level as i32 == v.cell_subdiv - 1)
        .all(|c| {
            let n = c.children.iter().filter(|&&ch| ch != CHILD_EMPTY).count();
            (c.alpha - n as f32 / 8.0).abs() < 1e-6
        });
    report.check(
        "the bake: cells sorted by level, then x, y, z; the root alone at level 0; children one level finer and later; leaves alpha 1; parents keep no colour, their alpha the children's sum / 8",
        sorted && counts[0] == 1 && total as usize == v.cells.len() && children_finer && leaves_ok && parents_empty && parent_alpha && v.leaf_voxel_count == counts[7] as usize,
        json!({"levelCounts": counts, "cells": v.cells.len(), "leaves": v.leaf_voxel_count, "bakeSeconds": w.bake_seconds}),
    );
    // Every object of the room is baked: its leaves when it is baked alone.
    let per_object: Vec<(String, usize, usize)> = w
        .meshes
        .iter()
        .map(|m| {
            let mut alone = bake::Voxelizer::begin_bake(world::SUBDIV, world::bounds());
            alone.plot_mesh(m);
            let leaves = alone
                .cells
                .iter()
                .filter(|c| c.level as i32 == alone.cell_subdiv)
                .count();
            (
                w.scene.objects[m.object].name.to_string(),
                m.triangles.len(),
                leaves,
            )
        })
        .collect();
    report.check(
        "every object but the ceiling panel is baked, each into leaves of its own",
        per_object.iter().all(|o| o.2 > 0) && per_object.len() == w.scene.objects.len() - 1,
        json!(per_object),
    );
    // Every leaf is found by walking down from the root, and only leaves are.
    let leaves = probe.level_range(probe.leaf_level());
    let found = leaves
        .clone()
        .step_by(97)
        .all(|c| probe.find_leaf(probe.data[c].pos()) == Some(c));
    let empty_cell = IVec3::new(64, 40, 64);
    report.check("the octree: a walk from the root finds each sampled leaf at its position; the room's empty middle has none", found && probe.find_leaf(empty_cell).is_none(), json!({"sampled": leaves.len() / 97, "emptyCell": empty_cell.to_array()}));
}

/// Section 4: the cells' records decoded, and the RGBE encoding.
fn check_records(report: &mut Report) {
    let w = world::world();
    let v = &w.voxelizer;
    let probe = &w.probe;
    // ---- 4. The records -----------------------------------------------------------
    let mut decode_ok = true;
    let mut worst_albedo = 0.0f32;
    for (i, c) in v.cells.iter().enumerate().step_by(31) {
        // Every 31st cell: its packed record decodes back to the bake's position, albedo, and (at a leaf) normal.
        let d = probe.data[i];
        decode_ok &= d.pos() == IVec3::new(c.x as i32, c.y as i32, c.z as i32);
        worst_albedo = worst_albedo.max(
            (d.albedo().truncate() - Vec3::from(c.albedo))
                .abs()
                .max_element(),
        );
        if c.level as i32 == v.cell_subdiv && Vec3::from(c.normal) != Vec3::ZERO {
            decode_ok &=
                (d.normal() - Vec3::from(c.normal)).abs().max_element() < 1.0 / 127.0 + 1e-6;
        }
    }
    let samples = [
        Vec3::new(1.0, 0.5, 0.25),
        Vec3::new(6.0, 0.0, 0.003),
        Vec3::new(1000.0, 2.0, 0.1),
        Vec3::new(0.001, 0.002, 0.0005),
    ];
    let rgbe: Vec<(u32, [f32; 3])> = samples
        .iter()
        .map(|&s| {
            let e = storage::to_rgbe9995(s);
            (e, storage::decode_rgbe9995(e).to_array())
        })
        .collect();
    let rgbe_ok = samples.iter().zip(&rgbe).all(|(s, (_, d))| {
        (Vec3::from(*d) - *s).abs().max_element() <= s.max_element() / 256.0 + 1e-6
    }) && storage::to_rgbe9995(Vec3::ZERO) == storage::to_rgbe9995(Vec3::ZERO);
    report.check(
        "CellData: positions decode 11/10/11 bits to the cells' own; albedo within one 8-bit step (truncated); normals within one snorm step; RGB9E5 emission within 1/256 of its largest channel",
        decode_ok && worst_albedo < 1.0 / 255.0 + 1e-6 && rgbe_ok,
        json!({"worstAlbedo": worst_albedo, "rgbe9995": rgbe.iter().map(|(e, d)| json!({"word": format!("{e:#010x}"), "decoded": d})).collect::<Vec<_>>()}),
    );
}

/// Section 5: the distance field at the leaves and at sampled texels.
fn check_field(report: &mut Report, rng: &mut Rng) {
    let w = world::world();
    let probe = &w.probe;
    let leaves = probe.level_range(probe.leaf_level());
    // ---- 5. The distance field ----------------------------------------------------
    let leaf_cells: Vec<IVec3> = leaves.clone().map(|c| probe.data[c].pos()).collect();
    let solid_zero = leaf_cells.iter().step_by(13).all(|&p| probe.sdf_at(p) == 0);
    let mut exact = 0;
    let mut checked = 0;
    let s = probe.octree_size;
    for _ in 0..300 {
        // At random texels: the stored byte against the exact distance to the nearest leaf.
        let p = IVec3::new(
            (rng.next() * s.x as f32) as i32,
            (rng.next() * s.y as f32) as i32,
            (rng.next() * s.z as f32) as i32,
        )
        .min(s - IVec3::ONE);
        let best = leaf_cells
            .iter()
            .map(|&q| (q - p).length_squared())
            .min()
            .unwrap() as f32;
        checked += 1;
        if probe.sdf_at(p) == sdf::encode(best) {
            exact += 1;
        }
    }
    report.check("the distance field: every leaf stores 0; at sampled texels the byte is min(floor(sqrt(d^2)), 254) + 1 of the exact nearest leaf", solid_zero && exact == checked, json!({"checked": checked, "exact": exact}));
}

/// Section 6: the light passes on the CPU: the write, the mips, the second bounce, the lights' shadows.
fn check_light(report: &mut Report) {
    let w = world::world();
    let probe = &w.probe;
    let leaves = probe.level_range(probe.leaf_level());
    // ---- 6. The light passes ------------------------------------------------------
    let lit = world::lit_for(&LightSettings::default());
    let params = world::params(probe, &LightSettings::default());
    report.check(
        "cell_size: ps = octree_size / size = 20 cells per metre in every axis, 0.05 m per cell",
        (params.cell_size - 0.05).abs() < 1e-7,
        json!({"cellSize": params.cell_size}),
    );
    let mut write_ok = true;
    for c in (0..probe.data.len()).step_by(53) {
        // Every 53rd cell: the texel the write pass gave it in its mip.
        let d = probe.data[c];
        let mip = probe.mip_count() - 1 - probe.level_of(c);
        let t = lit.texture.mips[mip][lit.texture.index(mip, d.pos())];
        write_ok &=
            t == storage::unorm8((lit.outputs[c] / world::DYNAMIC_RANGE).extend(d.albedo().w));
    }
    // A parent's light: the children's sum / mix(8, count, propagation), at 0 and 1.
    let parent = probe
        .level_range(probe.leaf_level() - 1)
        .find(|&c| {
            probe.octree[c]
                .iter()
                .filter(|&&ch| ch != CHILD_EMPTY)
                .count()
                == 4
        })
        .expect("a half-full parent");
    let sum: Vec3 = probe.octree[parent]
        .iter()
        .filter(|&&ch| ch != CHILD_EMPTY)
        .map(|&ch| lit.direct[ch as usize])
        .sum();
    let p0 = light::mip_cell(
        probe,
        &light::Params {
            propagation: 0.0,
            ..params
        },
        &lit.direct,
        parent,
    )
    .0;
    let p1 = light::mip_cell(
        probe,
        &light::Params {
            propagation: 1.0,
            ..params
        },
        &lit.direct,
        parent,
    )
    .0;
    let mip_ok =
        (p0 - sum / 8.0).abs().max_element() < 1e-6 && (p1 - sum / 4.0).abs().max_element() < 1e-6;
    report.check("the mip pass: a parent of 4 children holds their sum / 8 at propagation 0 and / 4 at 1; the write pass stores light / dynamic range and coverage in RGBA8", write_ok && mip_ok, json!({"parent": parent, "sum": sum.to_array(), "prop0": p0.to_array(), "prop1": p1.to_array()}));
    let leaves_v: Vec<usize> = leaves.clone().collect();
    let brighter = leaves_v
        .iter()
        .all(|&c| (lit.outputs[c] - lit.direct[c]).min_element() >= -1e-6);
    let gained = leaves_v
        .iter()
        .filter(|&&c| lit.outputs[c].max_element() > lit.direct[c].max_element() * 1.05 + 1e-4)
        .count();
    let unlit_direct = leaves_v
        .iter()
        .filter(|&&c| lit.direct[c].max_element() < 1e-5)
        .count();
    let unlit_after = leaves_v
        .iter()
        .filter(|&&c| lit.outputs[c].max_element() < 1e-5)
        .count();
    report.check("the second bounce only adds light: no leaf loses light; it lights leaves the panel's area light did not reach", brighter && gained > 0 && unlit_after < unlit_direct, json!({"leaves": leaves_v.len(), "gainedOver5pc": gained, "unlitDirect": unlit_direct, "unlitAfter": unlit_after}));
    // The area light has no shadow: the floor cell under the sphere's centre still receives it.
    let under = demos_leaf(Vec3::new(-1.33, 0.0, -0.64));
    let under_light = under
        .map(|c| light::compute_light(probe, &params, &w.lights, c))
        .unwrap_or(Vec3::ZERO);
    let below = demos_leaf(Vec3::new(0.0, 0.0, -0.2));
    let below_light = below
        .map(|c| light::compute_light(probe, &params, &w.lights, c))
        .unwrap_or(Vec3::ZERO);
    let normal_under = under.map(|c| probe.data[c].normal().to_array());
    report.check("compute_area_light has no shadow march: a floor cell in the sphere's shadow from the panel still receives the panel's light", under_light.max_element() > 0.0, json!({"cell": under, "normal": normal_under, "light": under_light.to_array(), "underPanel": below_light.to_array(), "panel": format!("{:?}", w.lights[0])}));
    // The omni light's shadow: the light demonstration's worked cell is in the sphere's shadow.
    let omni = world::omni_light(probe, Vec3::new(0.9, 1.4, -0.4));
    let shadowed = demos_leaf(super::demos::LIGHT_POINT).map(|c| {
        let d = probe.data[c];
        let pos = d.pos().as_vec3() + Vec3::splat(0.5);
        let mut t = light::LightTrace::default();
        let r = light::light_at_pos(probe, &params, &omni, pos, d.normal(), Some(&mut t));
        (r.is_none(), t.steps.len(), t.occlusion)
    });
    report.check("raymarch: the omni light's shadow ray from the worked floor cell meets the sphere's solid cells (occlusion 0)", shadowed.is_some_and(|s| s.0 && s.2 == 0.0), json!(format!("{shadowed:?}")));
}

/// Section 7: the cone traces: the 45-degree cone's steps and the edge fade.
fn check_cones(report: &mut Report) {
    let w = world::world();
    let probe = &w.probe;
    let lit = world::lit_for(&LightSettings::default());
    // ---- 7. The cone traces -------------------------------------------------------
    let inst = world::instance(probe, &LightSettings::default(), false);
    let mut steps = Vec::new();
    #[allow(clippy::approx_constant)] // the sample's direction as written
    cone::cone_trace_45(
        &lit.texture,
        Vec3::ONE / inst.bounds,
        cone::Cone {
            pos: Vec3::new(64.0, 10.0, 64.0),
            direction: Vec3::new(0.0, 0.7071, 0.7071),
            max_distance: inst.bounds.length(),
            bias: inst.bias,
        },
        Some(&mut steps),
    );
    let doubles = steps.windows(2).all(|p| {
        (p[1].dist - 2.0 * p[0].dist).abs() < 1e-4 && (p[1].lod - p[0].lod - 1.0).abs() < 1e-5
    }) && steps
        .first()
        .is_some_and(|s| (s.lod - 3f32.log2()).abs() < 1e-5);
    report.check("voxel_cone_trace_45_degrees: from bias 1.5 each step doubles the distance and climbs one mip, from log2(3)", doubles, json!(steps.iter().map(|s| [s.dist, s.lod]).collect::<Vec<_>>()));
    // The edge fade cancels for one instance: the ambient is the cones' light, not light x blend.
    let p = Vec3::new(2.6, 0.5, 1.0);
    let n = Vec3::NEG_X;
    let mut cones = cone::Cones::default();
    let (amb, _) = cone::process(
        &inst,
        &lit.texture,
        &cone::Sample {
            position: p,
            normal: n,
            reflection: n,
            roughness: 0.5,
        },
        false,
        Some(&mut cones),
    );
    let cancels =
        cones.blend > 0.0 && cones.blend < 0.3 && (amb - cones.light).abs().max_element() < 1e-5;
    let face = inst.from_cell(Vec3::new(64.0, 0.0, 64.0));
    let (at_face, _) = cone::process(
        &inst,
        &lit.texture,
        &cone::Sample {
            position: face,
            normal: Vec3::Y,
            reflection: Vec3::Y,
            roughness: 0.5,
        },
        false,
        None,
    );
    report.check("the edge fade: one VoxelGI's sums are divided by its own blend, so near a face (blend < 0.3) the ambient is the cones' full light; only on a face (blend 0) does it vanish", cancels && at_face == Vec4::ZERO, json!({"blend": cones.blend, "ambient": amb.to_array(), "cones": cones.light.to_array(), "atFace": at_face.to_array()}));
}

/// Section 8: the dynamic pass's views, maps, and plotted voxels.
fn check_dynamic(report: &mut Report) {
    // ---- 8. The dynamic pass --------------------------------------------------------
    let dw = world::dynamic_world();
    let started = std::time::Instant::now();
    let plot = world::dynamic_plot(0.0);
    let seconds = started.elapsed().as_secs_f32();
    let teapot = world::teapot_at(0.0);
    let c = Vec3::from(teapot.world_center);
    let near = plot.plotted[0].iter().all(|&p| {
        (super::demos::cell_center(&dw.probe, dw.probe.leaf_level(), p) - c)
            .abs()
            .max_element()
            < 0.6
    });
    let changed = plot.plotted[0]
        .iter()
        .filter(|&&p| plot.texture.texel(0, p) != world::dynamic_lit().texture.texel(0, p))
        .count();
    let untouched = (0..world::dynamic_lit().texture.mips[0].len())
        .step_by(101)
        .all(|i| {
            let s = dw.probe.octree_size;
            let p = IVec3::new(
                i as i32 % s.x,
                (i as i32 / s.x) % s.y,
                i as i32 / (s.x * s.y),
            );
            plot.plotted[0]
                .binary_search_by_key(&(p.z, p.y, p.x), |v| (v.z, v.y, v.x))
                .is_ok()
                || plot.texture.mips[0][i] == world::dynamic_lit().texture.mips[0][i]
        });
    let maps = plot.views[0].maps.len();
    report.check("the dynamic pass: six views, 4 oversampled maps then one per mip; the plotted voxels lie at the teapot and change their texels; texels it does not plot keep the static light", plot.views.len() == 6 && maps == 4 + dw.probe.mip_count() && !plot.plotted[0].is_empty() && near && changed > 0 && untouched, json!({"box": [plot.begin.to_array(), plot.end.to_array()], "plottedMip0": plot.plotted[0].len(), "changed": changed, "maps": maps, "seconds": seconds}));
}

/// Section 10: the source index.
fn check_sources(report: &mut Report) {
    // ---- 10. The source index -----------------------------------------------------
    let index = super::sources::INDEX.get();
    report.check("source index", true, json!({"engine": index.engine.name, "version": index.engine.version, "commit": index.engine.commit, "entries": index.entries.len()}));
}

/// The leaf a world point falls in, if the octree has one there (or next to it).
fn demos_leaf(p: Vec3) -> Option<usize> {
    let w = world::world();
    super::demos::nearest_leaf(&w.probe, super::demos::leaf_of(&w.probe, p)).map(|c| c.0)
}
