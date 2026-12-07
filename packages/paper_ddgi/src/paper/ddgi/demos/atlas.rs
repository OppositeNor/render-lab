//! The atlases (§3, Fig. 3): the irradiance atlas (8 × 8 texels a probe) and the
//! distance atlas (16 × 16), as the frame leaves them, each tile framed by its
//! gutter; the followed probe's tile outlined in both, linked to the probe.

use super::{followed, shown, waiting};
use crate::paper::ddgi::cpu::{DISTANCE_SIDE, Grid, IRRADIANCE_SIDE};
use crate::paper::ddgi::text::{tr, tr_with};
use glam::Vec4;
use lab::fetch::{Region, Source};
use lab::frame::{FrameContent, Readout};
use lab::palette;
use lab::shot::ShotState;
use lab::utility::draw::ball;
use lab::utility::inset::{Corner, Link, Outline, Picture, PictureInset};
use std::sync::Arc;

/// Which atlas an inset shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Irradiance,
    Distance,
}

impl Kind {
    fn side(self) -> i32 {
        match self {
            Kind::Irradiance => IRRADIANCE_SIDE,
            Kind::Distance => DISTANCE_SIDE,
        }
    }

    fn image(self) -> &'static str {
        match self {
            Kind::Irradiance => "irradiance",
            Kind::Distance => "distance",
        }
    }
}

pub fn draw(state: &ShotState, content: &mut FrameContent) {
    let grid = Grid::of(state);
    let Some(p) = followed(state, &grid) else {
        super::outside(content, state, &grid);
        return;
    };
    let irradiance = inset(state, content, Kind::Irradiance, p, None);
    let distance = inset(state, content, Kind::Distance, p, None);
    ball(
        content,
        grid.position(p),
        0.06,
        palette::PROBE_SELECTED,
        1.0,
    );
    let (Some(irradiance), Some(distance)) = (irradiance, distance) else {
        waiting(content);
        return;
    };
    content.insets.push(irradiance);
    content.insets.push(PictureInset {
        corner: Corner::BottomRight,
        ..distance
    });
    let c = grid.counts;
    content.readout = Some(Readout {
        title: tr("demos-atlas_title").into(),
        subtitle: tr_with("demos-atlas_subtitle", lab::args!(probe = p)),
        rows: vec![
            (
                tr("demos-atlas_grid").into(),
                format!("{} × {} × {}", c[0], c[1], c[2]),
                palette::text(),
            ),
            (
                tr("demos-atlas_irradiance").into(),
                size_text(&grid, Kind::Irradiance),
                palette::INCIDENT,
            ),
            (
                tr("demos-atlas_distance").into(),
                size_text(&grid, Kind::Distance),
                palette::VIEW,
            ),
        ],
        ..Default::default()
    });
}

/// The part of an atlas the grid's tiles cover, border included: (side + 2) per tile, x · y tiles a row, z rows.
pub fn used(grid: &Grid, kind: Kind) -> [u32; 2] {
    let tile = (kind.side() + 2) as u32;
    let c = grid.counts;
    [(c[0] * c[1]) as u32 * tile + 2, c[2] as u32 * tile + 2]
}

fn size_text(grid: &Grid, kind: Kind) -> String {
    let [w, h] = used(grid, kind);
    format!("{w} × {h}")
}

/// A texel of an atlas as a colour: irradiance tone mapped; a distance texel by the shot's choice (the mean, the
/// mean square, or σ), as a grey ramp up to the longest distance kept.
fn colour(kind: Kind, texel: Vec4, state: &ShotState, far: f32, exposure: f32) -> [u8; 3] {
    match kind {
        Kind::Irradiance => {
            let c = shown(texel.truncate(), exposure);
            [c.r(), c.g(), c.b()]
        }
        Kind::Distance => {
            let v = match state.p("ddgiDistanceShow").round() as i32 {
                1 => texel.y / (far * far),
                2 => (texel.y - texel.x * texel.x).abs().sqrt() / (0.25 * far),
                _ => texel.x / far,
            };
            let g = (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            [g / 3, g / 2 + g / 3, g]
        }
    }
}

/// An atlas's inset, `scale` pixels a texel, the followed probe's tile outlined and linked to it, and when given,
/// one of its interior texels outlined too.
pub fn inset(
    state: &ShotState,
    content: &mut FrameContent,
    kind: Kind,
    p: u32,
    texel: Option<[i32; 2]>,
) -> Option<PictureInset> {
    let grid = Grid::of(state);
    let [w, h] = used(&grid, kind);
    let key = format!("ddgi-atlas-{}", kind.image());
    let f = super::read(
        content,
        &key,
        Source::image(kind.image(), 0),
        Region::rect(0, 0, w, h),
    )?;
    let exposure = content.uniforms.overlay_params[0];
    let far = grid.max_distance();
    let scale = if kind == Kind::Irradiance {
        2
    } else {
        1
    };
    let (sw, sh) = (w as usize * scale, h as usize * scale);
    let mut rgba = vec![0u8; sw * sh * 4];
    for y in 0..sh {
        for x in 0..sw {
            // Each texel drawn as a block of scale × scale pixels, so the picture stays sharp.
            let t = f
                .texel([(x / scale) as i32, (y / scale) as i32])
                .unwrap_or(Vec4::ZERO);
            let [r, g, b] = colour(kind, t, state, far, exposure);
            rgba[(y * sw + x) * 4..][..4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    let side = kind.side();
    let origin = grid.atlas_texel(p, [-1, -1], side);
    let rect = |x: i32, y: i32, n: i32| {
        [
            x as f32 / w as f32,
            y as f32 / h as f32,
            (x + n) as f32 / w as f32,
            (y + n) as f32 / h as f32,
        ]
    };
    let mut outlines = vec![Outline {
        rect: rect(origin[0], origin[1], side + 2),
        color: palette::PROBE_SELECTED,
        width: 2.0,
        outside: true,
    }];
    if let Some(t) = texel {
        let q = grid.atlas_texel(p, t, side);
        outlines.push(Outline {
            rect: rect(q[0], q[1], 1),
            color: palette::SELECTED,
            width: 2.0,
            outside: true,
        });
    }
    let title = match kind {
        Kind::Irradiance => tr("demos-atlas_irradiance_title"),
        Kind::Distance => tr("demos-atlas_distance_title"),
    };
    let picture = Picture::Pixels {
        key: format!("{key}-{w}-{h}"),
        size: [sw, sh],
        rgba: Arc::new(rgba),
    };
    Some(PictureInset {
        outlines,
        link: Some(Link {
            from: grid.position(p),
            outline: 0,
        }),
        ..PictureInset::new(title, picture, [sw as f32, sh as f32])
    })
}
