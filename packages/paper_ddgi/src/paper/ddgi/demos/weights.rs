//! The query's weights (§5.2, Fig. 6) at the picked point X: its normal, the
//! test point moved off the surface by the bias, and the eight probes of its
//! cage, each linked to X by a line as thick as its share of the weights; the
//! readout each probe's backface and visibility weights, their product after the
//! crush, its trilinear weight, and its share, and the irradiance they give.
//! Read back from the pick pass.

use super::waiting;
use crate::paper::ddgi::cpu::Grid;
use crate::paper::ddgi::gpu::{self, PICK_STRIDE};
use crate::paper::ddgi::text::{tr, tr_with};
use egui::Color32;
use glam::Vec3;
use lab::fetch::{Region, Source};
use lab::frame::{FLAG_ARROW, FLAG_DASHED, FrameContent, Readout};
use lab::palette;
use lab::shot::ShotState;
use lab::view::ViewId;
use std::sync::Mutex;

/// One cage probe as the pick pass wrote it.
struct Cage {
    probe: u32,
    backface: f32,
    visibility: f32,
    weight: f32,
    trilinear: f32,
}

pub fn draw(state: &ShotState, content: &mut FrameContent) {
    let grid = Grid::of(state);
    let [x, n, wo] = gpu::picked(state);
    let bias = state.p("ddgiBias");
    let crush = state.p("ddgiCrush") > 0.5;
    let test = x + (n + 3.0 * wo) * bias;
    content.draw.point(x, 9.0, palette::SELECTED, 1.0);
    content.draw.text(x, "X", palette::SELECTED, [1.3, -0.4]);
    content
        .draw
        .segment(x, x + n * 0.4, palette::NORMAL, 1.0, 3.0, FLAG_ARROW);
    if bias > 0.0 && state.p("ddgiVisibility") > 0.5 {
        content
            .draw
            .segment(x, test, palette::VIEW, 1.0, 2.0, FLAG_DASHED);
        content.draw.point(test, 6.0, palette::VIEW, 1.0);
    }
    let bytes = (4 * 4 * PICK_STRIDE) as u64;
    let now = inputs(state);
    asked(gpu::generation(), &now);
    let read = super::read(
        content,
        "ddgi-weights-pick",
        Source::buffer("ddgiPickOut"),
        Region::bytes(0, bytes),
    );
    // Only a pick asked with the inputs shown now: after a change, the last one holds the old grid's probes.
    let Some(f) = read.filter(|f| answered(f.tag, &now)) else {
        waiting(content);
        return;
    };
    let v: Vec<f32> = f.words().into_iter().map(f32::from_bits).collect();
    if v.len() < 4 * PICK_STRIDE {
        waiting(content);
        return;
    }
    let cage: Vec<Cage> = (0..8)
        .map(|k| Cage {
            probe: v[4 + 8 * k] as u32,
            backface: v[5 + 8 * k],
            visibility: v[6 + 8 * k],
            weight: v[7 + 8 * k],
            trilinear: v[11 + 8 * k],
        })
        .collect();
    let total: f32 = cage.iter().map(|c| c.weight).sum::<f32>().max(1e-12);
    let mut rows = Vec::new();
    for c in &cage {
        // Each probe linked to X as thick as its share; a probe that hardly counts drawn faint and dashed.
        let share = c.weight / total;
        let at = grid.position(c.probe);
        let color = share_colour(share);
        let flags = if share < 0.02 {
            FLAG_DASHED
        } else {
            0
        };
        content.draw.segment(
            x,
            at,
            color,
            0.35 + 0.65 * share.sqrt(),
            1.0 + 10.0 * share,
            flags,
        );
        content.draw.point(at, 5.0 + 8.0 * share.sqrt(), color, 1.0);
        content
            .draw
            .text(at, format!("{:.0}%", 100.0 * share), color, [0.5, 1.4]);
        // The product crushed as the shader crushes it (ddgi_shading.wgsl), so the row's steps give its share.
        let product = (c.backface * c.visibility).max(1e-6);
        let crushed = if crush && product < 0.2 {
            product * product * product / 0.04
        } else {
            product
        };
        rows.push((
            tr_with("demos-weights_probe", lab::args!(probe = c.probe)),
            format!(
                "{:.2} × {:.2} → {:.2} × {:.2} → {:.0}%",
                c.backface,
                c.visibility,
                crushed,
                c.trilinear,
                100.0 * share
            ),
            color,
        ));
    }
    let e = Vec3::new(v[0], v[1], v[2]);
    rows.push((
        tr("demos-weights_irradiance").into(),
        format!("{:.3}  {:.3}  {:.3}", e.x, e.y, e.z),
        palette::INCIDENT,
    ));
    content.readout = Some(Readout {
        title: tr("demos-weights_title").into(),
        subtitle: tr("demos-weights_subtitle").into(),
        formula: None,
        formula_lit: None,
        rows,
    });
}

/// What a pick's result depends on besides the probes' data: the grid, the picked point and its normal, and the
/// weights' settings (not the camera, which moves the result only through the bias, and would hold it back while
/// the view orbits).
fn inputs(state: &ShotState) -> Vec<u32> {
    let [x, n, _] = gpu::picked(state);
    let mut v: Vec<f32> = Grid::of(state).counts.iter().map(|&c| c as f32).collect();
    v.extend(x.to_array());
    v.extend(n.to_array());
    v.extend(["ddgiBias", "ddgiBackface", "ddgiVisibility", "ddgiCrush"].map(|k| state.p(k)));
    v.into_iter().map(f32::to_bits).collect()
}

/// The picks asked lately, each view's: the program frame each was asked in (its read's tag) and its inputs.
static ASKED: Mutex<Vec<(ViewId, u64, Vec<u32>)>> = Mutex::new(Vec::new());

/// The pick asked in program frame `tag` with `inputs`, remembered (the last 64 asks).
fn asked(tag: u64, inputs: &[u32]) {
    let view = lab::view::current();
    let mut all = ASKED.lock().expect("the picks asked");
    if !all.iter().any(|(v, t, _)| *v == view && *t == tag) {
        all.push((view, tag, inputs.to_vec()));
    }
    let extra = all.len().saturating_sub(64);
    all.drain(..extra);
}

/// Whether the pick read in program frame `tag` was asked with `inputs`.
fn answered(tag: u64, inputs: &[u32]) -> bool {
    let view = lab::view::current();
    let all = ASKED.lock().expect("the picks asked");
    all.iter()
        .any(|(v, t, i)| *v == view && *t == tag && i == inputs)
}

/// A probe's colour by its share of the weights: dim blue when it hardly counts, the accent when it carries the point.
fn share_colour(share: f32) -> Color32 {
    let t = share.clamp(0.0, 0.5) * 2.0;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t) as u8;
    let (lo, hi) = (palette::OUTSIDE, palette::SELECTED);
    Color32::from_rgb(
        mix(lo.r(), hi.r()),
        mix(lo.g(), hi.g()),
        mix(lo.b(), hi.b()),
    )
}
