//! The probe rays (§4.2): the followed probe's n rays this frame, each a line
//! from the probe to its surfel coloured by the radiance it brings back (a miss
//! drawn short, toward the sky); and the surfel image, rays across and probes
//! down, the followed probe's row outlined.

use super::{Ray, followed, probe_rays, ray_colours, ray_count, shown, waiting};
use crate::paper::ddgi::cpu::Grid;
use crate::paper::ddgi::text::{tr, tr_with};
use lab::fetch::{Region, Source};
use lab::frame::{FrameContent, Readout};
use lab::palette;
use lab::shot::ShotState;
use lab::utility::draw::ball;
use lab::utility::inset::{Corner, Outline, Picture, PictureInset};
use std::sync::Arc;

pub fn draw(state: &ShotState, content: &mut FrameContent) {
    let grid = Grid::of(state);
    let Some(p) = followed(state, &grid) else {
        super::outside(content, state, &grid);
        return;
    };
    // Four times the scene's exposure: the surfels' light is faint beside the sun's patch.
    let exposure = 4.0 * content.uniforms.overlay_params[0];
    let image = surfel_image(state, content, &grid, p, exposure);
    let Some(rays) = probe_rays(content, state, p, 0.5) else {
        waiting(content);
        return;
    };
    let origin = grid.position(p);
    ball(content, origin, 0.06, palette::PROBE_SELECTED, 1.0);
    for (ray, color) in rays.iter().zip(ray_colours(&rays)) {
        // Each ray to its surfel, in the colour of the light it brings back.
        let flags = if ray.t < 0.0 {
            lab::frame::FLAG_DASHED
        } else {
            0
        };
        content
            .draw
            .segment(origin, ray.end, color, 0.85, 1.5, flags);
        if ray.t >= 0.0 {
            content.draw.point(ray.end, 3.5, color, 1.0);
        }
    }
    if let Some(inset) = image {
        content.insets.push(inset);
    }
    content.readout = Some(readout(&rays, p));
}

fn readout(rays: &[Ray], p: u32) -> Readout {
    let misses = rays.iter().filter(|r| r.t < 0.0).count();
    let mean = rays.iter().filter(|r| r.t >= 0.0).map(|r| r.t).sum::<f32>()
        / (rays.len() - misses).max(1) as f32;
    Readout {
        title: tr("demos-rays_title").into(),
        subtitle: tr_with(
            "demos-rays_subtitle",
            lab::args!(probe = p, rays = rays.len()),
        ),
        rows: vec![
            (
                tr("demos-rays_hits").into(),
                (rays.len() - misses).to_string(),
                palette::INCIDENT,
            ),
            (
                tr("demos-rays_misses").into(),
                misses.to_string(),
                palette::VIEW,
            ),
            (
                tr("demos-rays_mean").into(),
                format!("{mean:.2} m"),
                palette::text(),
            ),
        ],
        ..Default::default()
    }
}

/// The surfel radiance image (rays × probes), tone mapped, the followed probe's row outlined.
fn surfel_image(
    state: &ShotState,
    content: &mut FrameContent,
    grid: &Grid,
    p: u32,
    exposure: f32,
) -> Option<PictureInset> {
    let (n, probes) = (ray_count(state), grid.probes());
    let f = super::read(
        content,
        "ddgi-rays-image",
        Source::image("surfelRadiance", 0),
        Region::rect(0, 0, n, probes),
    )?;
    let mut rgba = Vec::with_capacity((n * probes * 4) as usize);
    for y in 0..probes {
        for x in 0..n {
            let c = shown(f.texel([x as i32, y as i32])?.truncate(), exposure);
            rgba.extend([c.r(), c.g(), c.b(), 255]);
        }
    }
    let picture = Picture::Pixels {
        key: format!("ddgi-surfels-{n}-{probes}"),
        size: [n as usize, probes as usize],
        rgba: Arc::new(rgba),
    };
    let row = [p as f32 / probes as f32, (p + 1) as f32 / probes as f32];
    Some(PictureInset {
        corner: Corner::TopRight,
        outlines: vec![Outline {
            rect: [0.0, row[0], 1.0, row[1]],
            color: palette::PROBE_SELECTED,
            width: 2.0,
            outside: true,
        }],
        x_axis: tr("demos-rays_axis_ray").into(),
        y_axis: tr("demos-rays_axis_probe").into(),
        ..PictureInset::new(tr("demos-rays_image"), picture, [160.0, 320.0])
    })
}
