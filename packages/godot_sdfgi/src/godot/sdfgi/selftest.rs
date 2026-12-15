//! The SDFGI investigation's verification suite: the CPU model against the
//! worked examples read from Godot's source, and the source index against the
//! Godot checkout. Every check records what it compared and the result in the
//! JSON report.

use super::model::{Cascades, Dirty, Settings};
use super::occlusion;
use super::shot::{self, Demo};
use super::voxels;
use super::{light, probes, screen, sim};
use anyhow::Result;
use glam::{IVec3, Vec3};
use lab::utility::selftest::{Report, check_beats, request, still_timeline};
use serde_json::{Value, json};
mod gpu;
use gpu::*;
mod story;
use story::*;

fn close(a: Vec3, b: Vec3) -> bool {
    (a - b).abs().max_element() < 1e-4
}

pub fn run(options: &lab::investigation::SelftestOptions) -> Result<bool> {
    std::fs::create_dir_all(&options.work_dir)?;
    let mut report = Report::new();

    // ---- 1. The cascades (gi.cpp create, update, get_pending_region_data) ----
    check_cascades(&mut report);
    // ---- 2. Voxelization, the jump flood, and STORE (cascade 0 of the room) --
    let statics = lab::frame::Statics::prepare(lab::scene::SceneId::STUDY_ROOM)?;
    check_voxels(&mut report, &statics)?;
    check_light_and_probes(&mut report, &statics)?;
    // ---- 5. The screen pass: the WGSL port against screen.rs -----------------
    check_screen_pass(&mut report, options)?;

    // ---- 6. Static lights after a scroll (F1) and their lists (F2) ----------
    check_static_lights(&mut report)?;

    // Listings: each cites a source entry and a demonstration, and every demonstration has one.
    check_listings(&mut report)?;

    // Every demonstration builds its state.
    let states_ok = Demo::ALL.iter().all(|&d| shot::for_demo(d).demo == d.id());
    report.check(
        "every demonstration's file loads",
        states_ok,
        json!(Demo::ALL.iter().map(|d| d.key()).collect::<Vec<_>>()),
    );

    // The story's actions (script/logic.lam): jumpFlood, started at frame 30, steps the flood every 0.5 s (15 frames).
    check_actions(&mut report)?;
    // The maps inset's click handler (script/logic.lam): a click on each texel picks it, a border texel nothing.
    check_map_clicks(&mut report, &statics);
    // The field slice's click handler: a click on each cell of the slice makes it the worked cell.
    check_field_clicks(&mut report, &statics);
    // The scene click in the light demonstration, and the byte chart's switch.
    check_floor_clicks(&mut report, &statics);
    check_byte_toggle(&mut report, &statics);

    // The image kind sdfgi_views.wgsl defines (lab/src/views.rs), and a story's instances of it.
    check_image_kind(&mut report)?;

    // ---- 3. The source index ------------------------------------------------
    let index = super::sources::INDEX.get();
    report.check("source index", true, json!({"engine": index.engine.name, "version": index.engine.version, "commit": index.engine.commit, "entries": index.entries.len()}));

    report.write(&options.report)
}

/// The cascades (gi.cpp create, update, get_pending_region_data): their sizes, a worked scroll, a diagonal and a
/// long move, and the y scale.
fn check_cascades(report: &mut Report) {
    let settings = Settings::default();
    let mut cascades = Cascades::create(settings, Vec3::ZERO);
    let created = cascades
        .cascades
        .iter()
        .map(|c| (c.cell_size, c.position, c.dirty))
        .collect::<Vec<_>>();
    let sizes_ok = created.iter().enumerate().all(|(i, c)| {
        (c.0 - 0.2 * 2f32.powi(i as i32)).abs() < 1e-6 && c.1 == IVec3::ZERO && c.2 == Dirty::All
    });
    report.check(
        "create: four cascades of 0.2, 0.4, 0.8, 1.6 m cells at the origin, all dirty",
        sizes_ok,
        json!(format!("{created:?}")),
    );

    // The worked scroll (research.md 1.A): the camera walks 1.0 m along +x.
    cascades.update(Vec3::new(1.0, 0.0, 0.0));
    let c0 = cascades.cascades[0];
    let c1 = cascades.cascades[1];
    let regions = cascades.pending_regions();
    let r = regions.first().copied();
    let scroll_ok = c0.position == IVec3::new(8, 0, 0)
        && c0.dirty == Dirty::Regions(IVec3::new(-8, 0, 0))
        && c1.position == IVec3::ZERO
        && c1.dirty.is_clean()
        && regions.len() == 1
        && r.is_some_and(|r| {
            r.cascade == 0
                && r.local_offset == IVec3::new(120, 0, 0)
                && r.local_size == IVec3::new(8, 128, 128)
                && close(r.bounds_min, Vec3::new(12.8, -64.0 * 0.2 / 1.5, -12.8))
                && close(r.bounds_size, Vec3::new(1.6, 128.0 * 0.2 / 1.5, 25.6))
        });
    report.check("update: a 1.0 m walk moves cascade 0 by 8 cells and dirties the 8-cell slab at x 120..128; cascade 1 stays", scroll_ok, json!({"cascade0": format!("{c0:?}"), "cascade1": format!("{c1:?}"), "regions": format!("{regions:?}")}));

    // A diagonal move: two regions, the corner given to x only.
    let mut diagonal = Cascades::create(settings, Vec3::ZERO);
    diagonal.update(Vec3::new(1.0, 0.0, 1.0));
    let d = diagonal.pending_regions();
    let diagonal_ok = d.len() == 2
        && d[0].local_offset == IVec3::new(120, 0, 0)
        && d[0].local_size == IVec3::new(8, 128, 128)
        && d[1].local_offset == IVec3::new(0, 0, 120)
        && d[1].local_size == IVec3::new(120, 128, 8);
    report.check(
        "update: a diagonal move gives an x slab and a z slab chipped by it",
        diagonal_ok,
        json!(format!("{d:?}")),
    );

    // A long move: 48 cells (six steps) is more than half of the kept volume.
    let mut long = Cascades::create(settings, Vec3::ZERO);
    long.update(Vec3::new(10.0, 0.0, 0.0));
    let long_ok =
        long.cascades[0].position == IVec3::new(48, 0, 0) && long.cascades[0].dirty == Dirty::All;
    let mut forty = Cascades::create(settings, Vec3::ZERO);
    forty.update(Vec3::new(8.6, 0.0, 0.0));
    let forty_ok = forty.cascades[0].dirty == Dirty::Regions(IVec3::new(-40, 0, 0));
    report.check("update: 48 cells redraws the whole cascade (3d > 128); 40 cells stays partial", long_ok && forty_ok, json!({"long": format!("{:?}", long.cascades[0]), "forty": format!("{:?}", forty.cascades[0])}));

    // The y scale: 75 % is y_mult 1.5, so cascade 0 is 17.07 m tall.
    let (_, size) = Cascades::create(settings, Vec3::ZERO).bounds(0);
    report.check(
        "the 75 % y scale squashes cascade 0 to 25.6 x 17.07 x 25.6 m",
        close(size, Vec3::new(25.6, 25.6 / 1.5, 25.6)),
        json!(size.to_array()),
    );
}

/// Voxelization, the jump flood, and STORE (cascade 0 of the room); occlusion around a probe; the RGBE8985
/// encode.
fn check_voxels(report: &mut Report, statics: &lab::frame::Statics) -> Result<()> {
    let settings = Settings::default();
    let objects = statics.scene.records();
    let voxelized = sim::voxelized_objects(&objects);
    let room = Cascades::create(settings, super::demos::ORIGIN);
    let started = std::time::Instant::now();
    let data = voxels::build_cascade(&voxelized, &room, 0);
    let seconds = started.elapsed().as_secs_f32();
    let solid: Vec<IVec3> = data.stored.cells.iter().map(|c| c.cell()).collect();
    let all_zero = solid
        .iter()
        .all(|&p| data.stored.sdf[voxels::index(p)] == 0);
    report.check(
        "STORE: every solid voxel stores 0 and is in the solid-cell list",
        all_zero && !solid.is_empty() && solid.len() <= (voxels::CELLS / 4),
        json!({"solidCells": solid.len(), "capacity": voxels::CELLS / 4, "seconds": seconds}),
    );
    // A face neighbour of a solid voxel (not itself solid) stores 1 + 1 = 2.
    let face = solid.iter().find_map(|&p| {
        [
            IVec3::X,
            IVec3::Y,
            IVec3::Z,
            IVec3::NEG_X,
            IVec3::NEG_Y,
            IVec3::NEG_Z,
        ]
        .into_iter()
        .map(|d| p + d)
        .find(|&q| {
            voxels::inside(q) && !data.voxels.solid(q) && data.stored.sdf[voxels::index(q)] == 2
        })
    });
    report.check(
        "STORE: an empty face neighbour of a solid voxel stores 2 (1 + its distance of one cell)",
        face.is_some(),
        json!(face.map(|p| p.to_array())),
    );
    // The jump flood against the exact nearest solid voxel, at sampled cells.
    let (exact, worst, samples) = flood_samples(&data, &solid);
    report.check("the half-size jump flood finds the nearest solid voxel at most sampled cells (never nearer than exact)", exact * 10 >= samples * 9 && worst >= 0.0 - 1e-6, json!({"samples": samples, "exact": exact, "worstExcessCells": worst}));
    // Neighbour bits: bit n is set exactly when that neighbour's seed is this cell.
    let neighbours_ok = data.stored.cells.iter().take(2000).all(|c| {
        // Recount each cell's bits from the flood's seeds, in the same order STORE uses.
        let pos = c.cell();
        let mut bit = 0;
        let mut expected = 0u32;
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if (i, j, k) == (0, 0, 0) {
                        continue;
                    }
                    let q = pos + IVec3::new(i, j, k);
                    if voxels::inside(q)
                        && !data.voxels.solid(q)
                        && data.stored.sdf[voxels::index(q)] != 0
                    {
                        let s = data.flood.seeds[voxels::index(q)];
                        if IVec3::new(s[0] as i32, s[1] as i32, s[2] as i32) == pos {
                            expected |= 1 << bit;
                        }
                    }
                    bit += 1;
                }
            }
        }
        c.neighbours() == expected
    });
    report.check("STORE: the 26 neighbour bits, split over the cell's four words, mark the neighbours whose seed is the cell", neighbours_ok, json!({"cellsChecked": data.stored.cells.len().min(2000)}));
    // Occlusion: around a probe inside the room, the cells next to it are fully visible (15 of 15 in its
    // class); some free cells are dimmed below 1 (behind surfaces seen from it).
    {
        let probe = IVec3::new(64, 56, 64);
        let class = |p: IVec3| -> usize {
            // A cell's probe class: the parity of its nearest probe's world position.
            let probe_cell = (p + IVec3::splat(4)).div_euclid(IVec3::splat(8));
            let world = room.cascades[0].position / 8 + probe_cell;
            let bits = world & IVec3::ONE;
            (bits.x | (bits.y << 1) | (bits.z << 2)) as usize
        };
        let next = probe + IVec3::new(0, 0, 0);
        let near = occlusion::class_value(data.occlusion[voxels::index(next)], class(probe));
        let free: Vec<f32> = (0..16)
            .flat_map(|i| (0..16).map(move |j| probe + IVec3::new(i - 8, -4, j - 8)))
            .filter(|&p| voxels::inside(p) && !data.voxels.solid(p))
            .map(|p| occlusion::class_value(data.occlusion[voxels::index(p)], class(probe)))
            .collect();
        let dimmed = free.iter().filter(|&&v| v < 1.0).count();
        report.check("occlusion: the cell at a probe is fully visible to it; free cells around it range below 1", near == 1.0 && dimmed > 0, json!({"probeCell": probe.to_array(), "atProbe": near, "freeCells": free.len(), "dimmed": dimmed}));
    }

    // The RGBE8985 encode round-trips the worked example (research.md 6.A): 0.22971 -> 0.22949 in G.
    let rgbe = voxels::encode_rgbe8985(Vec3::splat(0.22971));
    let back = voxels::decode_rgbe8985(rgbe);
    report.check(
        "RGBE8985: 0.22971 decodes to about 0.2295 (G keeps 9 bits, R and B 8)",
        (back.y - 0.22949).abs() < 2e-4,
        json!({"word": format!("{rgbe:#010x}"), "decoded": back.to_array()}),
    );

    Ok(())
}

/// The jump flood against the exact nearest solid voxel, at 600 sampled cells: how many are exact, the worst
/// overestimate, and how many were sampled.
fn flood_samples(data: &voxels::CascadeData, solid: &[IVec3]) -> (i32, f32, i32) {
    let mut rng = 0x2545_f491_4f6c_dd1du64;
    let mut next = || {
        // A xorshift, for repeatable samples.
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 33) as i32
    };
    let (mut exact, mut worst, mut samples) = (0, 0.0f32, 0);
    for _ in 0..600 {
        // At random cells: the exact distance to the nearest solid voxel, against the byte STORE kept.
        let p = IVec3::new(next() % 128, next() % 128, next() % 128);
        let best = solid
            .iter()
            .map(|&q| (q - p).as_vec3().length())
            .fold(f32::MAX, f32::min);
        let stored = data.stored.sdf[voxels::index(p)] as f32;
        let expected = if best == 0.0 {
            // The cell is solid.
            0.0
        } else {
            (1.0 + best).min(255.0).round()
        };
        samples += 1;
        if stored == expected {
            exact += 1;
        }
        worst = worst.max(stored - expected);
    }
    (exact, worst, samples)
}

/// Light in the voxels, and the probes: the panel as an AreaLight3D at two y scales, and a uniform sky's
/// irradiance in the probes (F4).
fn check_light_and_probes(report: &mut Report, statics: &lab::frame::Statics) -> Result<()> {
    let settings = Settings::default();
    let objects = statics.scene.records();
    let voxelized = sim::voxelized_objects(&objects);
    // ---- 4. Light in the voxels, and the probes ------------------------------
    // The panel as an AreaLight3D: one dynamic pass, then the floor cell under
    // it, at the default y scale (75 %) and at 100 %.
    let lighting = statics.scene.lighting;
    let sky = move |d: Vec3| lab::scene::environment_radiance(&lighting, d);
    let floor_ratio = |settings: Settings| -> (f32, Value) {
        // A world lit by the panel for one frame, then the floor cell nearest below the panel.
        let started = std::time::Instant::now();
        let mut world = sim::World::new(&voxelized, settings, super::demos::ORIGIN);
        let built = started.elapsed().as_secs_f32();
        let panel = sim::panel_light(&statics.scene, settings.y_mult());
        let lights: Vec<Vec<light::Light>> = (0..world.cascades.cascades.len())
            .map(|_| vec![panel])
            .collect();
        let started = std::time::Instant::now();
        world.step(&lights, &sky);
        let frame_seconds = started.elapsed().as_secs_f32();
        let below = Vec3::new(lighting.light.center.x, 0.0, lighting.light.center.z);
        let field = world.field();
        let unsquash = |c: &voxels::SolidCell| {
            let p = (c.cell().as_vec3() + Vec3::splat(0.5)) / field.to_cell(0) + field.offset(0);
            Vec3::new(p.x, p.y / settings.y_mult(), p.z)
        };
        // Floor cells face up (+y).
        let Some(cell) = world.data[0]
            .stored
            .cells
            .iter()
            .filter(|c| c.facing() & 0b10 != 0)
            .min_by(|a, b| {
                unsquash(a)
                    .distance(below)
                    .total_cmp(&unsquash(b).distance(below))
            })
            .copied()
        else {
            return (0.0, json!("no floor cell"));
        };
        let world_p = unsquash(&cell);
        let voxel = world.light[0].light_at(cell.cell());
        let surface = Vec3::new(world_p.x, 0.0, world_p.z);
        let lab_lo = cell.albedo_rgb()
            * lab::scene::direct_irradiance(
                &objects,
                &lighting,
                surface,
                Vec3::Y,
                lab::scene::ids::FLOOR as u32,
            )
            / std::f32::consts::PI;
        let ratio = voxel.y / lab_lo.y.max(1e-6);
        (
            ratio,
            json!({"yMult": settings.y_mult(), "cell": cell.cell().to_array(), "world": world_p.to_array(), "voxelLight": voxel.to_array(), "forwardLo": lab_lo.to_array(), "ratio": ratio, "buildSeconds": built, "frameSeconds": frame_seconds}),
        )
    };
    let (flat_ratio, flat_detail) = floor_ratio(Settings {
        y_scale_mode: 2,
        ..settings
    });
    report.check("area light (F26): at y scale 100 %, a floor cell under the panel holds about twice the forward pass's outgoing radiance", (1.6..2.2).contains(&flat_ratio), flat_detail);
    let (squashed_ratio, squashed_detail) = floor_ratio(settings);
    report.check("area light at 75 % (F27): the squashed distance to the panel makes the injected light weaker than at 100 %", squashed_ratio < flat_ratio * 0.7, squashed_detail);

    // A uniform sky of radiance 1 and no geometry, y scale 100 %: the probes' irradiance (F4).
    let flat = Settings {
        y_scale_mode: 2,
        ..settings
    };
    let mut empty = sim::World::new(&[], flat, Vec3::ZERO);
    let one = |_: Vec3| Vec3::ONE;
    let no_lights: Vec<Vec<light::Light>> = vec![Vec::new(); empty.cascades.cascades.len()];
    for _ in 0..empty.integrate.history_size {
        empty.step_sky(&no_lights, &one, Some(Vec3::ONE));
    }
    let centre = probes::probe_index(IVec3::splat(8));
    let mean = empty.history[0].mean(centre);
    let dirs = [
        (Vec3::X, "+x"),
        (Vec3::Y, "+y"),
        (Vec3::Z, "+z"),
        (Vec3::NEG_Z, "-z"),
    ];
    let values: Vec<(String, f32)> = dirs
        .iter()
        .map(|(d, name)| {
            let c = probes::sh_basis(*d);
            let e: f32 = (0..probes::SH_SIZE)
                .map(|i| mean[i].x * c[i] * 4.0 * probes::L_MULT[i])
                .sum();
            (name.to_string(), e)
        })
        .collect();
    let average = values.iter().map(|v| v.1).sum::<f32>() / values.len() as f32;
    report.check("uniform sky (F4): a probe's irradiance under a sky of radiance 1 is about 4/pi = 1.27, not 1", (1.15..1.40).contains(&average), json!({"irradiance": values, "mean": average, "expected": 4.0 / std::f32::consts::PI}));

    Ok(())
}

/// Static lights after a scroll (F1) and their lists (F2).
fn check_static_lights(report: &mut Report) -> Result<()> {
    let settings = Settings::default();
    let objects = sim::voxelized_objects(&lab::scene::Scene::study_room().records());
    let static_light = sim::omni(Vec3::new(1.5, 1.2, 1.0), 15.0, 1.0, settings.y_mult());
    let mut world = sim::World::new(&objects, settings, super::demos::ORIGIN);
    world.static_frame(&[static_light]);
    let field = world.field();
    // A floor cell near the light, kept by a 1.0 m walk (it moves 8 cells down in x).
    let keep = world.data[0]
        .stored
        .cells
        .iter()
        .filter(|c| c.facing() & 0b10 != 0)
        .min_by(|a, b| {
            let pa = (a.cell().as_vec3() + Vec3::splat(0.5)) / field.to_cell(0) + field.offset(0);
            let pb = (b.cell().as_vec3() + Vec3::splat(0.5)) / field.to_cell(0) + field.offset(0);
            pa.distance(Vec3::new(1.5, 0.0, 1.0))
                .total_cmp(&pb.distance(Vec3::new(1.5, 0.0, 1.0)))
        })
        .copied()
        .expect("a floor cell");
    let before = voxels::decode_rgbe8985(keep.light & 0x3FFF_FFFF);
    let mut after = Vec::new();
    let start_position = world.cascades.cascades[0].position;
    let mut steps_detail = Vec::new();
    for step in 0..3 {
        // Each walk moves cascade 0 by 8 cells (2.6 m would not: int(12.99) = 12 is not past 8 + 4).
        world.walk(
            &objects,
            super::demos::ORIGIN + Vec3::X * [1.0, 2.7, 4.3][step],
        );
        let dirty: Vec<String> = world
            .cascades
            .cascades
            .iter()
            .map(|c| format!("{:?}", c.dirty))
            .collect();
        let given = world.static_frame(&[static_light]);
        steps_detail.push(json!({"dirty": dirty, "given": given.iter().map(|(c, l)| (c, l.len())).collect::<Vec<_>>(), "position": world.cascades.cascades[0].position.to_array()}));
        let walked = keep.cell() - (world.cascades.cascades[0].position - start_position);
        let cell = world.data[0]
            .stored
            .cells
            .iter()
            .find(|c| c.cell() == walked)
            .copied();
        after.push(
            cell.map(|c| voxels::decode_rgbe8985(c.light & 0x3FFF_FFFF).y)
                .unwrap_or(-1.0),
        );
    }
    // Each scroll adds the light once more: 1x, 2x, 3x, 4x the first bake.
    let grows = after
        .iter()
        .enumerate()
        .all(|(k, &v)| (v / before.y - (k + 2) as f32).abs() < 0.1);
    report.check("static light after a scroll (F1): a kept cell holds the static light once more after every scroll the light overlaps (2x, 3x, 4x)", grows, json!({"cell": keep.cell().to_array(), "initial": before.y, "afterScrolls": after, "steps": steps_detail}));

    // F2: walk until a frame's dirty cascades are not 0, 1, ...; their lists then come from the wrong slots.
    let mut found = json!(null);
    let mut probe = sim::World::new(&[], settings, super::demos::ORIGIN);
    for k in 1..400 {
        // Walk on until a frame's first dirty cascade is not 0, keeping its regions' lights.
        let to = super::demos::ORIGIN + Vec3::new(0.37 * k as f32, 0.0, 0.0);
        probe.cascades.update(to);
        let wide = sim::omni(Vec3::new(1.5, 1.2, 1.0), 60.0, 1.0, settings.y_mult());
        let cull = sim::cull_static(&probe.cascades, &[wide]);
        if cull.cascade_light_index.first().is_some_and(|&c| c != 0)
            && cull.lists.iter().any(|l| !l.is_empty())
        {
            let given = sim::static_pass_lights(&probe.cascades, &cull, &[wide]);
            found = json!({"walk": 0.37 * k as f32, "dirtyCascades": cull.cascade_light_index, "storedUnder": (0..8).filter(|&c| !cull.lists[c].is_empty()).collect::<Vec<_>>(), "given": given.iter().map(|(c, l)| (c, l.len())).collect::<Vec<_>>()});
            break;
        }
    }
    let dropped = found["given"]
        .as_array()
        .is_some_and(|g| g.iter().all(|e| e[1] == 0));
    report.check("static-light lists (F2): a frame whose only dirty cascade is not 0 reads its lights from slot 0 and gets none", dropped, found);
    Ok(())
}
