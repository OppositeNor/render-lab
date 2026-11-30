//! Chapter 2: the bounds, the octree, the leaves.

use super::*;

// ---------------------------------------------------------------------------
// Chapter 2: the bounds, the octree, the leaves.

pub(super) fn bounds_demo(state: &ShotState, w: &World, content: &mut FrameContent) {
    let v = &w.voxelizer;
    let s = v.octree_size();
    let rows = vec![
        row(
            "size",
            format!(
                "{:.1} x {:.1} x {:.1} m",
                world::SIZE.x,
                world::SIZE.y,
                world::SIZE.z
            ),
            palette::AABB,
        ),
        row(
            tr("demos-longest_axis"),
            format!("x: 1 << {} = {}", v.cell_subdiv, s[0]),
            palette::AABB,
        ),
        row(
            tr("demos-shorter_axes"),
            format!("y {} (3.2 m), z {}", s[1], s[2]),
            palette::AABB,
        ),
        row(
            tr("demos-po2_bounds"),
            format!("{:.1} m cube", v.po2_bounds.size.x),
            palette::OBB,
        ),
        row(
            "cell_size",
            format!("{:.0} cm", v.cell_size * 100.0),
            palette::AABB,
        ),
        row(
            tr("demos-levels"),
            format!("{}", v.cell_subdiv + 1),
            palette::AABB,
        ),
        row(
            tr("demos-dense_cells"),
            format!("{}", s[0] * s[1] * s[2]),
            palette::text(),
        ),
        row(
            tr("demos-bake_time"),
            format!("{:.2} s", w.bake_seconds),
            palette::text_dim(),
        ),
    ];
    content.readout = Some(readout(
        tr("demos-bounds"),
        tr("demos-bounds_subtitle"),
        lit_rows(state, rows),
    ));
}

pub(super) fn octree_demo(state: &ShotState, w: &World, content: &mut FrameContent) {
    let probe = &w.probe;
    let level = state.p("octreeLevel").round() as i32;
    let mut rows = Vec::new();
    for (l, &c) in probe.level_counts.iter().enumerate() {
        let color = if l as i32 == level {
            palette::SELECTED
        } else {
            palette::AABB
        };
        rows.push(row(
            tr_with("demos-level_n", lab::args!(level = l)),
            format!("{c}"),
            color,
        ));
    }
    // The worked triangle's descent.
    if state.p("workedTriangle") > 0.5 {
        rows.extend(triangle_descent(state, w, content));
    }
    // The worked leaf's columns.
    if state.p("workedLeaf") > 0.5 {
        rows.extend(leaf_columns(state, w, content));
    }
    content.readout = Some(readout(
        tr("demos-octree"),
        tr("demos-octree_subtitle"),
        lit_rows(state, rows),
    ));
}

/// The worked triangle's descent through the octree to `descentLevel`, and the separating-axis test on the first
/// child it skipped at the deepest level drawn (to `satStep`); its row.
fn triangle_descent(
    state: &ShotState,
    w: &World,
    content: &mut FrameContent,
) -> Vec<(String, String, Color32)> {
    let mut rows = Vec::new();
    let tri = worked_triangle(w);
    let pts: Vec<Vec3> = [0, 1, 2, 0].iter().map(|&k| tri.vtx[k] + NODE).collect();
    content.draw.polyline(&pts, palette::SELECTED, 1.0, 3.0);
    // The level being entered in full, the one above it fading: the
    // children the triangle overlaps lit, the ones it misses dim.
    let shown = state.p("descentLevel");
    for d in descent(w) {
        // A box fades in as its level comes, holds a level, dims the next, then goes.
        let age = shown - d.level as f32;
        let a = if age < 0.0 {
            (1.0 + age).max(0.0)
        } else if age < 1.0 {
            1.0
        } else if age < 2.0 {
            0.3
        } else {
            0.0
        };
        if a <= 0.0 {
            continue;
        }
        if d.overlaps {
            wire_box(
                content,
                d.aabb.position + NODE,
                d.aabb.size,
                palette::SELECTED,
                a,
                2.0,
            );
        } else {
            wire_box(
                content,
                d.aabb.position + NODE,
                d.aabb.size,
                palette::text_dim(),
                a * 0.4,
                1.0,
            );
        }
    }
    let deepest = descent(w)
        .iter()
        .filter(|d| d.overlaps && d.level as f32 <= shown)
        .map(|d| d.level)
        .max()
        .unwrap_or(0);
    let count = descent(w)
        .iter()
        .filter(|d| d.overlaps && d.level == deepest)
        .count();
    label(
        content,
        state,
        tri.vtx[0] + NODE + Vec3::Y * 0.06,
        tr_with("demos-descent", lab::args!(level = deepest, count = count)),
        palette::SELECTED,
    );
    // The separating-axis test on the first child it skipped at the deepest level drawn.
    let step = state.p("satStep").round() as i32;
    if step > 0
        && let Some(sk) = descent(w)
            .iter()
            .find(|d| !d.overlaps && d.level == deepest.max(1))
    {
        // The stage at which the test separates them, named in the readout.
        let stage = bake::triangle_box_stage(sk.aabb.center(), sk.aabb.size * 0.5, &tri.vtx);
        wire_box(
            content,
            sk.aabb.position + NODE,
            sk.aabb.size,
            palette::MISMATCH,
            1.0,
            2.0,
        );
        let text = match stage {
            bake::SatStage::EdgeAxis(k) => tr_with("demos-sat_edge", lab::args!(k = k + 1)),
            bake::SatStage::BoxAxis(a) => {
                tr_with("demos-sat_box", lab::args!(axis = ["x", "y", "z"][a]))
            }
            bake::SatStage::Plane => tr("demos-sat_plane").to_string(),
            bake::SatStage::Overlap => tr("demos-sat_overlap").to_string(),
        };
        rows.push(row(tr("demos-sat"), text, palette::MISMATCH));
    }
    rows
}

/// The worked leaf's 4 x 4 columns along the dominant axis, as far as `leafColumns`, their hits, and its rows.
fn leaf_columns(
    state: &ShotState,
    w: &World,
    content: &mut FrameContent,
) -> Vec<(String, String, Color32)> {
    let mut rows = Vec::new();
    let (aabb, cell) = worked_leaf(w);
    let tri = worked_triangle(w);
    wire_box(
        content,
        aabb.position + NODE,
        aabb.size,
        palette::SELECTED,
        1.0,
        2.0,
    );
    let s = bake::leaf_sample(
        &bake::Face {
            tri: &tri,
            albedo: Vec3::ONE,
            emission: Vec3::ZERO,
        },
        aabb,
    );
    let n = state.p("leafColumns").round().clamp(0.0, 16.0) as usize;
    let mut hits = 0;
    for c in s.columns.iter().take(n) {
        // Each column up to `leafColumns`, bright where the triangle crosses it, its hit marked.
        let color = if c.hit.is_some() {
            palette::VIEW
        } else {
            palette::text_dim()
        };
        wire_box(
            content,
            c.from + NODE,
            c.to - c.from,
            color,
            if c.hit.is_some() {
                0.9
            } else {
                0.3
            },
            1.0,
        );
        if let Some(h) = c.hit {
            ball(content, h + NODE, 0.003, palette::VIEW, 1.0);
            hits += 1;
        }
    }
    rows.push(row(
        tr("demos-leaf"),
        format!("({}, {}, {})", cell.x, cell.y, cell.z),
        palette::SELECTED,
    ));
    rows.push(row(
        tr("demos-dominant_axis"),
        ["x", "y", "z"][s.closest_axis].to_string(),
        palette::SELECTED,
    ));
    rows.push(row(
        tr("demos-columns_hit"),
        format!("{hits} / {n}"),
        palette::VIEW,
    ));
    rows.push(row(
        "alpha",
        format!("{:.4}", hits as f32 / 16.0),
        palette::VIEW,
    ));
    rows
}
