//! The octahedral map (Cigolle et al. 2014), around the followed probe: the
//! sphere of directions (`ddgiUnfold` 0) pressed onto the octahedron
//! |x| + |y| + |z| = 1 (1), then flattened into the square, its lower half folded
//! out over the diagonals (2). Lines of latitude and longitude follow the fold,
//! the upper half warm and the lower half cool, and the followed texel's
//! direction is a dot that lands on its texel of the square.

use super::followed;
use super::update::texel;
use crate::paper::ddgi::cpu::{self, Grid, IRRADIANCE_SIDE};
use crate::paper::ddgi::text::{tr, tr_with};
use egui::Color32;
use glam::{Vec2, Vec3};
use lab::frame::{FrameContent, Readout};
use lab::palette;
use lab::shot::ShotState;

/// The map's radius around the probe, metres.
const RADIUS: f32 = 0.55;

/// Where direction d is drawn at unfold u, relative to the probe: the map's pole is the room's +z (as the probes'
/// maps are, ddgiOctEncode), so the square ends up in the xy plane, facing the camera.
fn place(d: Vec3, u: f32) -> Vec3 {
    let oct = d / (d.x.abs() + d.y.abs() + d.z.abs());
    let e = cpu::oct_encode(d);
    let flat = Vec3::new(e.x, e.y, 0.0);
    if u <= 1.0 {
        d.lerp(oct, u)
    } else {
        oct.lerp(flat, u - 1.0)
    }
}

fn world(center: Vec3, v: Vec3) -> Vec3 {
    center + RADIUS * v
}

fn line(content: &mut FrameContent, center: Vec3, dirs: &[Vec3], u: f32, color: Color32) {
    let points: Vec<Vec3> = dirs.iter().map(|&d| world(center, place(d, u))).collect();
    content.draw.polyline(&points, color, 0.9, 1.6);
}

pub fn draw(state: &ShotState, content: &mut FrameContent) {
    let grid = Grid::of(state);
    let Some(p) = followed(state, &grid) else {
        super::outside(content, state, &grid);
        return;
    };
    let center = grid.position(p);
    let u = state.p("ddgiUnfold").clamp(0.0, 2.0);
    let (upper, lower) = (palette::INCIDENT, palette::VIEW);
    for k in 1..12 {
        // A line of latitude, its points around the pole.
        let z = 1.0 - 2.0 * k as f32 / 12.0;
        let r = (1.0 - z * z).sqrt();
        let dirs: Vec<Vec3> = (0..=96)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 96.0;
                Vec3::new(r * a.cos(), r * a.sin(), z)
            })
            .collect();
        line(
            content,
            center,
            &dirs,
            u,
            if z >= 0.0 {
                upper
            } else {
                lower
            },
        );
    }
    for k in 0..16 {
        // A line of longitude, pole to pole, drawn in its two halves.
        let a = std::f32::consts::TAU * (k as f32 + 0.5) / 16.0;
        let half = |from: f32, to: f32| -> Vec<Vec3> {
            (0..=24)
                .map(|i| {
                    let z = from + (to - from) * i as f32 / 24.0;
                    let r = (1.0 - z * z).max(0.0).sqrt();
                    Vec3::new(r * a.cos(), r * a.sin(), z)
                })
                .collect()
        };
        line(content, center, &half(1.0, 0.0), u, upper);
        line(content, center, &half(0.0, -0.999), u, lower);
    }
    let t = texel(state);
    let d = cpu::texel_direction(t, IRRADIANCE_SIDE);
    let at = world(center, place(d, u));
    content.draw.point(at, 9.0, palette::SELECTED, 1.0);
    content
        .draw
        .segment(center, at, palette::SELECTED, 0.8, 2.0, 0);
    if u > 1.5 {
        // The square and its texel grid, once the map lies flat.
        let s = IRRADIANCE_SIDE as f32;
        for i in 0..=IRRADIANCE_SIDE {
            let c = -1.0 + 2.0 * i as f32 / s;
            let alpha = (u - 1.5) * 2.0 * 0.5;
            let flat = |e: Vec2| world(center, Vec3::new(e.x, e.y, 0.0));
            content.draw.segment(
                flat(Vec2::new(c, -1.0)),
                flat(Vec2::new(c, 1.0)),
                palette::text_dim(),
                alpha,
                1.0,
                0,
            );
            content.draw.segment(
                flat(Vec2::new(-1.0, c)),
                flat(Vec2::new(1.0, c)),
                palette::text_dim(),
                alpha,
                1.0,
                0,
            );
        }
    }
    let e = cpu::oct_encode(d);
    content.readout = Some(Readout {
        title: tr("demos-octahedral_title").into(),
        subtitle: tr_with("demos-octahedral_subtitle", lab::args!(x = t[0], y = t[1])),
        rows: vec![
            (
                tr("demos-octahedral_direction").into(),
                format!("{:.2}  {:.2}  {:.2}", d.x, d.y, d.z),
                palette::SELECTED,
            ),
            (
                tr("demos-octahedral_square").into(),
                format!("{:.3}  {:.3}", e.x, e.y),
                palette::text(),
            ),
        ],
        ..Default::default()
    });
}
