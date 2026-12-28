//! Chapter 7: a pixel's cones.

use super::*;

// ---------------------------------------------------------------------------
// Chapter 7: a pixel's cones.

/// The worked pixel's cones, as `process` traces them.
pub fn pixel_cones(state: &ShotState, w: &World, eye_pos: Vec3) -> (Vec3, Vec3, Cones, Vec4, Vec4) {
    let (p, n) = pixel_point(state, &w.scene);
    // The view reflected about the normal, then the pixel's cones through the probe's instance.
    let v = (eye_pos - p).normalize();
    let r = lab::scene::reflect(-v, n);
    let inst = world::instance(
        &w.probe,
        &LightSettings::default(),
        state.p("interior") > 0.5,
    );
    let mut cones = Cones::default();
    let (amb, spec) = cone::process(
        &inst,
        &world::lit_for(&LightSettings::default()).texture,
        &cone::Sample {
            position: p,
            normal: n,
            reflection: r,
            roughness: state.p("sphereRoughness"),
        },
        state.p("quality") > 0.5,
        Some(&mut cones),
    );
    (p, n, cones, amb, spec)
}

pub(super) fn pixel_demo(state: &ShotState, w: &World, content: &mut FrameContent) {
    let probe = &w.probe;
    let e = eye(content);
    let (p, n, cones, amb, spec) = pixel_cones(state, w, e);
    let inst = world::instance(probe, &LightSettings::default(), false);
    let mut rows = vec![row(
        tr("demos-tag"),
        tr("demos-tag_value"),
        palette::text_dim(),
    )];
    if state.p("workedPixel") > 0.5 {
        ball(content, p, 0.02, palette::SELECTED, 1.0);
        content.points.push(("pixel.point".into(), p));
        mark_pixel(content, state, p, 0.06);
        content.draw.segment(
            p,
            p + n * 0.25,
            palette::NORMAL,
            1.0,
            2.0,
            lab::frame::FLAG_ARROW,
        );
        let shown = state.p("conesShown").round() as usize;
        let steps = state.p("coneSteps").round() as usize;
        // The first `conesShown` diffuse cones and the specular one, each to `coneSteps` steps.
        for (dir, _w, st, _c) in cones.diffuse.iter().take(shown) {
            draw_cone_world(content, &inst, cones.position, *dir, st, steps, 0.9);
        }
        if state.p("specCone") > 0.5
            && let Some((dir, _tan, st, _c)) = &cones.specular
        {
            draw_cone_world(content, &inst, cones.position, *dir, st, steps, 1.0);
        }
        rows.push(row(
            tr("demos-cell_position"),
            v3(cones.position),
            palette::VIEW,
        ));
        rows.push(row(
            tr("demos-edge_blend"),
            format!("{:.3}", cones.blend),
            palette::VIEW,
        ));
        let last = shown.min(cones.diffuse.len());
        if let Some((_, _, st, c)) = cones.diffuse.get(last.saturating_sub(1)) {
            rows.push(row(
                tr_with("demos-cone_n", lab::args!(n = last.max(1))),
                tr_with(
                    "demos-cone_alpha",
                    lab::args!(steps = st.len(), alpha = format!("{:.2}", c.w)),
                ),
                palette::VIEW,
            ));
            if let Some(s) = st.get(steps.min(st.len()).saturating_sub(1)) {
                step_rows(&mut rows, s);
            }
        }
        if let Some((_, tan, st, _)) = &cones.specular {
            rows.push(row(
                tr("demos-spec_cone"),
                tr_with(
                    "demos-spec_value",
                    lab::args!(
                        angle = format!("{:.1}", tan.atan().to_degrees()),
                        steps = st.len()
                    ),
                ),
                palette::REFLECTED,
            ));
        }
    }
    rows.push(row(tr("demos-ambient"), v4(amb), palette::INCIDENT));
    rows.push(row(tr("demos-reflection"), v4(spec), palette::REFLECTED));
    content.readout = Some(readout(
        tr("demos-pixel"),
        tr("demos-pixel_subtitle"),
        lit_rows(state, rows),
    ));
}

/// A cone of the screen pass (positions in the instance's cells).
fn draw_cone_world(
    content: &mut FrameContent,
    inst: &cone::Instance,
    start: Vec3,
    dir: Vec3,
    steps: &[ConeStep],
    shown: usize,
    alpha: f32,
) {
    let to_world = |dist: f32| inst.from_cell(start + dir * dist);
    let shown_steps = &steps[..shown.min(steps.len())];
    let reach = shown_steps.last().map_or(1.0, |s| s.dist);
    content
        .draw
        .segment(to_world(0.0), to_world(reach), palette::VIEW, alpha, 2.0, 0);
    for s in shown_steps {
        // Each step a circle of the cone's width there, coloured by what it sampled (a dot when too wide).
        let r = s.diameter * 0.5 / inst.to_cell_scale;
        let c = if s.sample.w > 0.0 {
            light_color(s.sample.truncate() / s.sample.w.max(1e-3) * inst.dynamic_range)
        } else {
            palette::text_dim()
        };
        if r <= MAX_CIRCLE {
            circle(content, to_world(s.dist), r, c, alpha);
        } else {
            ball(content, to_world(s.dist), 0.02, c, alpha);
        }
    }
}
