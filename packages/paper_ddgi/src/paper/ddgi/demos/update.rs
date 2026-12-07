//! Eq. 1 on one texel (§4.4): the followed probe's texel direction drawn as an
//! arrow from the probe; each of its rays drawn as thick as its weight
//! max(0, texel · ray); the readout this frame's weighted mean of the rays, α,
//! the texel as the frame left it, and the value it held before (Eq. 1 solved
//! for it); the texel outlined in the atlas.

use super::atlas::{self, Kind};
use super::{followed, probe_rays, waiting};
use crate::paper::ddgi::cpu::{self, Grid, IRRADIANCE_SIDE};
use crate::paper::ddgi::text::{tr, tr_with};
use glam::Vec3;
use lab::fetch::{Region, Source};
use lab::frame::{FLAG_ARROW, FrameContent, Readout};
use lab::palette;
use lab::shot::ShotState;
use lab::utility::draw::ball;

/// The texel the shot follows.
pub fn texel(state: &ShotState) -> [i32; 2] {
    let k = |key: &str| (state.p(key).round() as i32).clamp(0, IRRADIANCE_SIDE - 1);
    [k("ddgiTexelX"), k("ddgiTexelY")]
}

pub fn draw(state: &ShotState, content: &mut FrameContent) {
    let grid = Grid::of(state);
    let Some(p) = followed(state, &grid) else {
        super::outside(content, state, &grid);
        return;
    };
    let t = texel(state);
    let q = grid.atlas_texel(p, t, IRRADIANCE_SIDE);
    // Every read asked for first: the atlas's inset, the texel now, the probe's rays.
    let inset = atlas::inset(state, content, Kind::Irradiance, p, Some(t));
    let now = super::read(
        content,
        "ddgi-update-texel",
        Source::image("irradiance", 0),
        Region::rect(q[0] as u32, q[1] as u32, 1, 1),
    );
    let rays = probe_rays(content, state, p, 0.5);
    let origin = grid.position(p);
    let dir = cpu::texel_direction(t, IRRADIANCE_SIDE);
    ball(content, origin, 0.06, palette::PROBE_SELECTED, 1.0);
    content.draw.segment(
        origin,
        origin + dir * 0.7,
        palette::SELECTED,
        1.0,
        4.0,
        FLAG_ARROW,
    );
    let (Some(rays), Some(now), Some(inset)) = (rays, now, inset) else {
        waiting(content);
        return;
    };
    // The read must hold the texel asked for: just after the texel changes, the last read is still the old one's.
    let Some(texel) = now.texel(q) else {
        waiting(content);
        return;
    };
    for (ray, color) in rays.iter().zip(super::ray_colours(&rays)) {
        // Each ray as thick and as opaque as its weight toward the texel; rays behind it faint.
        let w = dir.dot(ray.dir).max(0.0);
        content
            .draw
            .segment(origin, ray.end, color, 0.15 + 0.85 * w, 0.5 + 5.0 * w, 0);
    }
    content.insets.push(inset);
    let light: Vec<(Vec3, Vec3)> = rays.iter().map(|r| (r.dir, r.radiance)).collect();
    let mean = cpu::irradiance_mean(dir, &light).unwrap_or(Vec3::ZERO);
    let after = texel.truncate();
    // The α of the update that wrote the texel (its fourth channel, ddgiUpdateIrradianceCS): 0 on a first update.
    let alpha = texel.w;
    // The texel before that update, from Eq. 1: after = (1 − α)·mean + α·before; unknown when α is 0 (nothing of
    // it is kept) or when the texel and the rays were read after different frames.
    let same_frame = lab::fetch::get("ddgi-rays-radiance").is_some_and(|r| r.tag == now.tag);
    let before = (alpha > 0.0 && same_frame).then(|| (after - (1.0 - alpha) * mean) / alpha);
    let counted = rays.iter().filter(|r| dir.dot(r.dir) >= 1e-6).count();
    let rgb = |v: Vec3| format!("{:.3}  {:.3}  {:.3}", v.x, v.y, v.z);
    content.readout = Some(Readout {
        title: tr("demos-update_title").into(),
        subtitle: tr_with(
            "demos-update_subtitle",
            lab::args!(
                probe = p,
                x = t[0],
                y = t[1],
                counted = counted,
                rays = rays.len()
            ),
        ),
        formula: Some(tr("formula-eq1").into()),
        formula_lit: None,
        rows: vec![
            (
                tr("demos-update_old").into(),
                before.map_or_else(|| "—".to_string(), rgb),
                palette::text_dim(),
            ),
            (tr("demos-update_mean").into(), rgb(mean), palette::INCIDENT),
            (
                tr("demos-update_alpha").into(),
                format!("{alpha:.2}"),
                palette::text(),
            ),
            (tr("demos-update_new").into(), rgb(after), palette::SELECTED),
        ],
    });
}
