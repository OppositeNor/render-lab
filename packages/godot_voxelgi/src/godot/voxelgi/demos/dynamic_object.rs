//! Chapter 6: a dynamic object.

use super::*;

// ---------------------------------------------------------------------------
// Chapter 6: a dynamic object.

/// How much brighter the dynamic texels are drawn than stored.
const DYNAMIC_GAIN: f32 = 4.0;

pub(super) fn dynamic_demo(state: &ShotState, content: &mut FrameContent) {
    let dw = world::dynamic_world();
    let probe = &dw.probe;
    let dx = state.p("dynamicX");
    let plot = world::dynamic_plot(dx);
    let size = plot.end - plot.begin;
    let mut rows = vec![row(
        tr("demos-dynamic_box"),
        format!("{} x {} x {}", size.x, size.y, size.z),
        palette::SELECTED,
    )];
    // The oversampled box, in the world.
    let m = super::super::dynamic::MULTIPLIER as f32;
    let bmin = probe.from_cell(plot.begin.as_vec3() / m) + NODE;
    let bmax = probe.from_cell(plot.end.as_vec3() / m) + NODE;
    wire_box(content, bmin, bmax - bmin, palette::SELECTED, 0.8, 1.5);
    if state.p("dynamicVoxels") > 0.5 {
        rows.extend(plotted_voxels(state, probe, &plot, content));
    }
    let view = state.p("dynamicView").round() as i32;
    if (0..6).contains(&view) {
        rows.extend(view_maps(state, &plot, (dx, view), content));
    }
    let maps = super::super::dynamic::OVERSAMPLED + probe.mip_count();
    rows.push(row(
        tr("demos-dispatches"),
        tr_with("demos-dispatches_value", lab::args!(views = 6, per = maps)),
        palette::text_dim(),
    ));
    content.readout = Some(readout(
        tr("demos-dynamic"),
        tr("demos-dynamic_subtitle"),
        lit_rows(state, rows),
    ));
}

/// The voxels the dynamic pass plotted into the chosen mip, four times brighter than stored, and their rows.
fn plotted_voxels(
    state: &ShotState,
    probe: &Probe,
    plot: &super::super::dynamic::Plot,
    content: &mut FrameContent,
) -> Vec<(String, String, Color32)> {
    let mut rows = Vec::new();
    let mip = state
        .p("dynamicMip")
        .round()
        .clamp(0.0, (probe.mip_count() - 1) as f32) as usize;
    let level = probe.mip_count() - 1 - mip;
    let half = 0.5 * (1 << mip) as f32 / probe.to_cell_scale;
    // Drawn four times brighter than stored (the room's direct light is dim in 8 bits).
    let points: Vec<(Vec3, f32, Color32)> = plot.plotted[mip]
        .iter()
        .filter_map(|&p| {
            let t = plot.texture.texel(mip, p);
            (t.w > 0.0).then(|| {
                (
                    cell_center(probe, level, p),
                    half * 0.85,
                    light_color(t.truncate() * world::DYNAMIC_RANGE * DYNAMIC_GAIN),
                )
            })
        })
        .collect();
    if 2.0 * half > 0.12 {
        // Big voxels as wire boxes, small ones as balls.
        for (p, h, c) in &points {
            wire_box(
                content,
                *p - Vec3::splat(*h / 0.85),
                Vec3::splat(2.0 * *h / 0.85),
                *c,
                0.9,
                1.5,
            );
        }
    } else {
        balls(content, &points, 1.0);
    }
    rows.push(row(
        tr("demos-dynamic_gain"),
        format!("x {DYNAMIC_GAIN}"),
        palette::text_dim(),
    ));
    rows.push(row(
        tr_with("demos-plotted_mip", lab::args!(mip = mip)),
        format!("{}", plot.plotted[mip].len()),
        palette::SELECTED,
    ));
    rows
}

/// One view of the dynamic pass (`view` of 0..6, the object at `dynamicX` = `dx`): its rows, the first map's
/// albedo, and the chosen shrink map's light, as insets.
fn view_maps(
    state: &ShotState,
    plot: &super::super::dynamic::Plot,
    (dx, view): (f32, i32),
    content: &mut FrameContent,
) -> Vec<(String, String, Color32)> {
    let mut rows = Vec::new();
    let v = &plot.views[view as usize];
    let level = state
        .p("shrinkLevel")
        .round()
        .clamp(0.0, (v.maps.len() - 1) as f32) as usize;
    let map = &v.maps[level];
    let dir = ["+x", "+y", "+z", "-x", "-y", "-z"][view as usize];
    rows.push(row(
        tr("demos-view"),
        format!(
            "{dir}: {} x {}",
            v.maps[0].rect_size.x, v.maps[0].rect_size.y
        ),
        palette::SELECTED,
    ));
    rows.push(row(
        tr("demos-shrink_map"),
        tr_with(
            "demos-shrink_map_value",
            lab::args!(
                level = level,
                w = map.rect_size.x,
                h = map.rect_size.y,
                mip = map.mipmap
            ),
        ),
        palette::SELECTED,
    ));
    // The first map's albedo, and the chosen map's light.
    let first = &v.maps[0];
    let (aw, ah) = (first.rect_size.x as usize, first.rect_size.y as usize);
    let albedo: Vec<u8> = (0..ah)
        .rev()
        .flat_map(|y| (0..aw).map(move |x| (y, x)))
        .flat_map(|(y, x)| {
            // Rows from the top, so +y is up; an uncovered texel is the dark ground.
            let a = v.albedo[y * aw + x];
            if a.w > 0.0 {
                [
                    (a.x * 255.0) as u8,
                    (a.y * 255.0) as u8,
                    (a.z * 255.0) as u8,
                    255,
                ]
            } else {
                [16, 16, 20, 255]
            }
        })
        .collect();
    let mut ins = PictureInset::new(
        tr_with("demos-view_albedo", lab::args!(dir = dir)),
        Picture::Pixels {
            key: format!("dyn-albedo-{dx}-{view}"),
            size: [aw, ah],
            rgba: Arc::new(albedo),
        },
        [320.0, 320.0 * ah as f32 / aw.max(1) as f32],
    );
    ins.corner = Corner::TopLeft;
    content.insets.push(ins);
    let (lw, lh) = (map.rect_size.x as usize, map.rect_size.y as usize);
    let light: Vec<u8> = (0..lh)
        .rev()
        .flat_map(|y| (0..lw).map(move |x| (y, x)))
        .flat_map(|(y, x)| {
            let l = map.light[y * lw + x];
            // The light per covered texel, its coverage divided out, brightened as the voxels are.
            if l.w > 0.0 {
                let c = light_color(l.truncate() / l.w.max(1e-3) * DYNAMIC_GAIN);
                [c.r(), c.g(), c.b(), 255]
            } else {
                [16, 16, 20, 255]
            }
        })
        .collect();
    let mut ins = PictureInset::new(
        tr_with("demos-view_light", lab::args!(level = level)),
        Picture::Pixels {
            key: format!("dyn-light-{dx}-{view}-{level}"),
            size: [lw.max(1), lh.max(1)],
            rgba: Arc::new(light),
        },
        [320.0, 320.0 * lh as f32 / lw.max(1) as f32],
    );
    ins.corner = Corner::TopRight;
    content.insets.push(ins);
    rows
}
