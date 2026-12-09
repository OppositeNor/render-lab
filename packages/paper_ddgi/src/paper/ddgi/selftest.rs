//! The DDGI investigation's verification suite: the properties the method
//! rests on, on the CPU (the octahedral map and its gutters, the ray spiral,
//! Eq. 1's estimate, Chebyshev's bound, a white furnace through the query);
//! the WGSL passes against their CPU mirror (cpu.rs) on the GPU's own inputs,
//! read back after a frame (passes.rs); and the package's files. Every check
//! records what it compared and the result.

use super::cpu::{self, Atlas, DISTANCE_SIDE, Grid, IRRADIANCE_SIDE, Weights};
use super::shot::{self, Demo};
use anyhow::Result;
use glam::{Vec2, Vec3, Vec4};
use lab::utility::selftest::{Report, Rng};
use serde_json::json;

mod passes;
mod story;

pub fn run(options: &lab::investigation::SelftestOptions) -> Result<bool> {
    std::fs::create_dir_all(&options.work_dir)?;
    let mut report = Report::new();
    check_octahedral(&mut report);
    check_gutters(&mut report);
    check_atlas(&mut report);
    check_spiral(&mut report);
    check_estimate(&mut report);
    check_chebyshev(&mut report);
    check_furnace(&mut report);
    passes::check(&mut report)?;
    story::check(&mut report, options.timeline.as_deref())?;
    check_listings(&mut report);
    let states_ok = Demo::ALL.iter().all(|&d| shot::for_demo(d).demo == d.id());
    report.check(
        "every demonstration's file loads",
        states_ok,
        json!(Demo::ALL.iter().map(|d| d.key()).collect::<Vec<_>>()),
    );
    report.write(&options.report)
}

/// Cigolle et al. 2014's map is a bijection of the sphere onto the square: a direction encoded and decoded comes
/// back, and every texel's direction falls back into that texel.
fn check_octahedral(report: &mut Report) {
    let mut rng = Rng(0x0dd9_1e55);
    let worst = (0..20_000)
        .map(|_| {
            let v = rng.unit();
            (cpu::oct_decode(cpu::oct_encode(v)) - v).length()
        })
        .fold(0.0f32, f32::max);
    let mut misplaced = 0;
    for side in [IRRADIANCE_SIDE, DISTANCE_SIDE] {
        for y in 0..side {
            for x in 0..side {
                // The texel's direction, encoded, lands in texel (x, y).
                let u = (cpu::oct_encode(cpu::texel_direction([x, y], side)) + Vec2::ONE) * 0.5;
                let back = [(u.x * side as f32) as i32, (u.y * side as f32) as i32];
                misplaced += i32::from(back != [x, y]);
            }
        }
    }
    report.check(
        "the octahedral map (Cigolle et al. 2014, Listings 1-2): decode(encode(v)) = v, and each texel's direction encodes into its own texel",
        worst < 1e-5 && misplaced == 0,
        json!({"directions": 20_000, "worstError": worst, "texelsMisplaced": misplaced}),
    );
}

/// Each gutter texel copies the interior texel the octahedron continues into (Fig. 3): its direction is next to
/// the direction of the edge texel it borders, so filtering across the tile's edge blends neighbours on the sphere.
fn check_gutters(report: &mut Report) {
    let mut worst = 0.0f32;
    for side in [IRRADIANCE_SIDE, DISTANCE_SIDE] {
        let texel_angle = std::f32::consts::PI / side as f32;
        for y in -1..=side {
            for x in -1..=side {
                let inside = (0..side).contains(&x) && (0..side).contains(&y);
                if inside {
                    continue;
                }
                // The gutter's source against the interior texel beside the gutter, in texel angles.
                let source = cpu::texel_direction(cpu::gutter_source([x, y], side), side);
                let edge = cpu::texel_direction([x.clamp(0, side - 1), y.clamp(0, side - 1)], side);
                worst = worst.max(source.angle_between(edge) / texel_angle);
            }
        }
    }
    report.check(
        "the gutters (Fig. 3): every gutter texel's source lies within two texels' angle of the edge texel it borders",
        worst < 2.0,
        json!({"worstInTexelAngles": worst}),
    );
}

/// The atlas layout (Fig. 3, the lab's tiling): for the largest grid, every probe's tile, gutter
/// included, lies inside the atlas, and each of its texels names that probe and texel back.
fn check_atlas(report: &mut Report) {
    let grid = Grid { counts: [8, 8, 8] };
    let mut wrong = 0;
    for (side, size) in [
        (IRRADIANCE_SIDE, cpu::IRRADIANCE_ATLAS),
        (DISTANCE_SIDE, cpu::DISTANCE_ATLAS),
    ] {
        for p in 0..grid.probes() {
            for y in -1..=side {
                for x in -1..=side {
                    // The texel's place in the atlas, and the probe and texel it names back.
                    let q = grid.atlas_texel(p, [x, y], side);
                    let inside =
                        q[0] >= 0 && q[1] >= 0 && q[0] < size[0] as i32 && q[1] < size[1] as i32;
                    wrong += i32::from(!inside || grid.atlas_place(q, side) != Some((p, [x, y])));
                }
            }
        }
    }
    report.check(
        "the atlas layout (Fig. 3): for 8 × 8 × 8 probes every tile and gutter fits the atlas and names its probe and texel back",
        wrong == 0,
        json!({"probes": grid.probes(), "wrong": wrong}),
    );
}

/// The spherical Fibonacci spiral spreads its points evenly (§4.2): every octant holds an eighth of them, and the
/// points' mean is the centre, for the ray counts the dock offers; and a rotation keeps them unit length.
fn check_spiral(report: &mut Report) {
    let mut rows = Vec::new();
    let mut ok = true;
    for n in [64u32, 144, 256] {
        let rotation = cpu::rotation(n * 31 + 7);
        let points: Vec<Vec3> = (0..n).map(|r| cpu::ray_direction(rotation, r, n)).collect();
        let mean = points.iter().copied().sum::<Vec3>() / n as f32;
        let mut octants = [0u32; 8];
        for p in &points {
            let k =
                usize::from(p.x > 0.0) | usize::from(p.y > 0.0) << 1 | usize::from(p.z > 0.0) << 2;
            octants[k] += 1;
        }
        let spread = octants
            .iter()
            .map(|&c| (c as f32 - n as f32 / 8.0).abs())
            .fold(0.0, f32::max);
        let unit = points.iter().all(|p| (p.length() - 1.0).abs() < 1e-5);
        ok &= mean.length() < 0.05 && spread <= 0.25 * n as f32 / 8.0 + 2.0 && unit;
        rows.push(json!({"rays": n, "meanLength": mean.length(), "octants": octants}));
    }
    report.check(
        "the rays' spiral (§4.2): rotated spherical Fibonacci points are unit length, centred, and fill every octant evenly",
        ok,
        json!(rows),
    );
}

/// Eq. 1's estimate is the cosine-weighted mean radiance around the texel's direction: under radiance
/// L(ω) = 1 + ω·a, the mean over the hemisphere around n is 1 + (2/3) a·n (∫ cos = π, ∫ (ω·a) cos = (2π/3) a·n).
fn check_estimate(report: &mut Report) {
    let n_rays = 4096;
    let rotation = cpu::rotation(5);
    let a = Vec3::new(0.3, -0.5, 0.2);
    let rays: Vec<(Vec3, Vec3)> = (0..n_rays)
        .map(|r| {
            let d = cpu::ray_direction(rotation, r, n_rays);
            (d, Vec3::splat(1.0 + d.dot(a)))
        })
        .collect();
    let mut worst = 0.0f32;
    for y in 0..IRRADIANCE_SIDE {
        for x in 0..IRRADIANCE_SIDE {
            let t = cpu::texel_direction([x, y], IRRADIANCE_SIDE);
            let mean = cpu::irradiance_mean(t, &rays).unwrap_or(Vec3::ZERO).x;
            worst = worst.max((mean - (1.0 + 2.0 / 3.0 * a.dot(t))).abs());
        }
    }
    report.check(
        "Eq. 1's estimate: the cosine-weighted mean of 4096 rays under L = 1 + ω·a is 1 + (2/3) a·n in every texel",
        worst < 5e-3,
        json!({"rays": n_rays, "worstError": worst}),
    );
}

/// Chebyshev's one-tailed inequality (Donnelly and Lauritzen 2006, Eq. 5) bounds the share of distances at least
/// t, past the mean: σ² / (σ² + (t − μ)²) ≥ P(d ≥ t), for random sets of distances; the biased weight the query
/// takes stays in [0, 1], is 1 up to the biased mean, and never falls below the unbiased bound.
fn check_chebyshev(report: &mut Report) {
    let mut rng = Rng(0xc4eb);
    let mut violations = 0;
    let mut tests = 0;
    for _ in 0..500 {
        // A set of distances, its moments, and the bound at receivers past the mean.
        let ds: Vec<f32> = (0..64)
            .map(|_| rng.range(0.2, 1.0) * rng.range(0.5, 3.0))
            .collect();
        let mu = ds.iter().sum::<f32>() / 64.0;
        let m2 = ds.iter().map(|d| d * d).sum::<f32>() / 64.0;
        let var = m2 - mu * mu;
        for k in 1..=8 {
            let t = mu + 0.25 * k as f32;
            let share = ds.iter().filter(|&&d| d >= t).count() as f32 / 64.0;
            let bound = var / (var + (t - mu) * (t - mu));
            tests += 1;
            violations += i32::from(bound + 1e-6 < share);
        }
    }
    let biased_ok = (cpu::chebyshev(1.0, 1.1, 1.0 + cpu::MEAN_BIAS) - 1.0).abs() < 1e-6
        && (0..100).all(|i| {
            let t = 1.0 + i as f32 * 0.05;
            let w = cpu::chebyshev(1.0, 1.2, t);
            (0.0..=1.0).contains(&w) && w + 1e-6 >= cpu::chebyshev_bound(1.0, 1.2, t)
        });
    report.check(
        "Chebyshev's one-tailed bound (D&L 2006, Eq. 5) is never below the true share of distances past t; the biased weight is in [0, 1], 1 up to the biased mean, and never below the bound",
        violations == 0 && biased_ok,
        json!({"tests": tests, "violations": violations}),
    );
}

/// A white furnace through the query: probes that all hold the same value c, and see nothing near, give π·c at
/// every point and normal, whatever the weights (they are normalised).
fn check_furnace(report: &mut Report) {
    let grid = Grid { counts: [8, 4, 8] };
    let c = Vec3::new(0.2, 0.5, 0.9);
    let irradiance = Atlas {
        size: cpu::IRRADIANCE_ATLAS,
        texels: vec![c.extend(1.0); (cpu::IRRADIANCE_ATLAS[0] * cpu::IRRADIANCE_ATLAS[1]) as usize],
    };
    let distance = Atlas {
        size: cpu::DISTANCE_ATLAS,
        texels: vec![
            Vec4::new(100.0, 10_000.0, 0.0, 1.0);
            (cpu::DISTANCE_ATLAS[0] * cpu::DISTANCE_ATLAS[1]) as usize
        ],
    };
    let mut rng = Rng(0xf0);
    let mut worst = 0.0f32;
    for k in 0..2000 {
        // A point in the room with a random normal and view, under every on/off mix of the weights.
        let x = Vec3::new(
            rng.range(-3.0, 3.0),
            rng.range(0.0, 3.0),
            rng.range(-3.0, 3.0),
        );
        let weights = Weights {
            backface: k & 1 == 0,
            visibility: k & 2 == 0,
            crush: k & 4 == 0,
            bias: 0.2,
        };
        let q = cpu::query(
            &grid,
            &irradiance,
            &distance,
            weights,
            [x, rng.unit(), rng.unit()],
        );
        worst = worst.max(
            ((q.irradiance - std::f32::consts::PI * c) / c)
                .abs()
                .max_element(),
        );
    }
    report.check(
        "a white furnace: the query of probes that all hold c returns π·c at every point, under every mix of weights",
        worst < 1e-4,
        json!({"points": 2000, "worstRelativeError": worst}),
    );
}

fn check_listings(report: &mut Report) {
    let index = super::sources::INDEX.get();
    let listings = super::pseudocode::all();
    let bad = lab::utility::listings::unsourced(listings, index, &Demo::ALL.map(Demo::key));
    report.check(
        "every listing cites an index entry and a demonstration",
        bad.is_empty(),
        json!({"listings": listings.len(), "bad": bad}),
    );
}
