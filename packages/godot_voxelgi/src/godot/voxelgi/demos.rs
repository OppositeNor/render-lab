//! What each demonstration of the VoxelGI investigation shows: the room
//! shaded with the WGSL port of the screen pass, and the structures of the CPU
//! model (bake.rs, storage.rs, sdf.rs, light.rs, dynamic.rs, cone.rs) drawn over
//! it. Everything a frame shows is computed from the shot's values and the
//! world (world.rs), built once, and its variants, kept once computed.

mod dynamic_object;
mod lighting;
mod octree;
mod pixel;
mod records;
use dynamic_object::*;
use lighting::*;
use octree::*;
use pixel::*;
use records::*;

use super::bake::{self, Aabb, CHILD_EMPTY, Triangle};
use super::cone::{self, Cones};
use super::light::{self, ConeStep, LightTrace};
use super::sdf;
use super::shot::Demo;
use super::storage::Probe;
use super::world::{self, LightSettings, NODE, World};
use crate::godot::voxelgi::text::{tr, tr_with};
use egui::Color32;
use glam::{IVec3, Vec3, Vec4};
use lab::frame::{FrameContent, Readout, Statics};
use lab::layout::FrameUniforms;
use lab::palette;
use lab::scene::{Scene, ids};
use lab::shot::ShotState;
use lab::utility::draw::{ball, circle, label, row, wire_box};
use lab::utility::inset::{Corner, Marker, Picture, PictureInset};
use std::sync::{Arc, OnceLock};

// ---------------------------------------------------------------------------
// Drawing helpers.

/// Points of `r` metres, each dimmed to a ghost where the scene's objects
/// hide it from the camera (the overlay has no depth test of its own).
fn balls(content: &mut FrameContent, points: &[(Vec3, f32, Color32)], alpha: f32) {
    let eye = eye(content);
    let objects = &content.objects;
    let seen = light::par_map(0..points.len(), |i| {
        // A ball hidden behind the room's surfaces from the eye is drawn faint.
        let (p, r, _) = points[i];
        let d = p - eye;
        let dist = d.length();
        let hit = lab::scene::trace_scene(
            objects,
            eye,
            d / dist.max(1e-6),
            (dist - 2.5 * r).max(0.0),
            u32::MAX,
        );
        if hit.is_hit() {
            0.12
        } else {
            1.0
        }
    });
    for (&(p, r, c), a) in points.iter().zip(seen) {
        ball(content, p, r, c, alpha * a);
    }
}

/// The largest circle drawn, metres: a cone's farther samples (or a march's
/// longer steps) are drawn as dots, so they do not cover the room.
const MAX_CIRCLE: f32 = 0.8;

/// The rows' colours, the lit row (`focusRow`) in the selection colour.
fn lit_rows(
    state: &ShotState,
    rows: Vec<(String, String, Color32)>,
) -> Vec<(String, String, Color32)> {
    let focus = state.p("focusRow").round() as i32;
    rows.into_iter()
        .enumerate()
        .map(|(i, (a, b, c))| {
            if i as i32 == focus {
                // The focus row is lit.
                (a, b, palette::SELECTED)
            } else {
                (a, b, c)
            }
        })
        .collect()
}

fn readout(title: &str, subtitle: &str, rows: Vec<(String, String, Color32)>) -> Readout {
    Readout {
        title: title.into(),
        subtitle: subtitle.into(),
        formula: None,
        formula_lit: None,
        rows,
    }
}

/// A radiance as a display colour (the lab's tone map).
fn light_color(light: Vec3) -> Color32 {
    let [r, g, b] = lab::scene::display_rgb(light, 1.0);
    Color32::from_rgb(r, g, b)
}

fn unit_color(c: Vec3) -> Color32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
    Color32::from_rgb(q(c.x), q(c.y), q(c.z))
}

/// Coverage (alpha) as the story's blue ramp.
fn alpha_color(a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    unit_color(Vec3::new(0.08, 0.12, 0.25).lerp(Vec3::new(0.35, 0.75, 1.0), a))
}

fn v3(v: Vec3) -> String {
    format!("({:.2}, {:.2}, {:.2})", v.x, v.y, v.z)
}

fn v4(v: Vec4) -> String {
    format!("({:.2}, {:.2}, {:.2}, {:.2})", v.x, v.y, v.z, v.w)
}

// ---------------------------------------------------------------------------
// The probe's geometry in the world.

/// The depth (the leaf level).
pub fn depth(probe: &Probe) -> usize {
    probe.leaf_level()
}

/// A cell's centre in the world: level `level`, position `p` in that level's cells.
pub fn cell_center(probe: &Probe, level: usize, p: IVec3) -> Vec3 {
    let scale = (1 << (depth(probe) - level)) as f32;
    probe.from_cell((p.as_vec3() + Vec3::splat(0.5)) * scale) + NODE
}

/// A cell's minimum corner and size in the world.
pub fn cell_box(probe: &Probe, level: usize, p: IVec3) -> (Vec3, Vec3) {
    let scale = (1 << (depth(probe) - level)) as f32;
    let size = Vec3::splat(scale / probe.to_cell_scale);
    (probe.from_cell(p.as_vec3() * scale) + NODE, size)
}

/// The leaf cell a world point falls in.
pub fn leaf_of(probe: &Probe, p: Vec3) -> IVec3 {
    probe.to_cell(p - NODE).floor().as_ivec3()
}

/// The settings of the light the drawn cells and slices use.
fn light_settings(state: &ShotState) -> LightSettings {
    LightSettings {
        dynamic_range: state.p("dynamicRange"),
        propagation: state.p("propagation"),
        two_bounces: state.p("bounces") > 1.5,
    }
}

// ---------------------------------------------------------------------------
// Worked elements.

/// The teapot's record (with the dynamic offset in the dynamic demonstration).
fn teapot_record(scene: &Scene) -> lab::layout::ObjectData {
    scene.records()[ids::TEAPOT]
}

/// The bake's worked point: where a ray from the room's +x side meets the
/// teapot's spout side, at the teapot's mid height.
pub fn bake_point(scene: &Scene) -> Vec3 {
    let t = teapot_record(scene);
    // Where a ray from beside the teapot, low and toward its centre, meets its surface.
    let c = Vec3::from(t.world_center);
    let ro = c + Vec3::new(2.0, 0.02, 0.4);
    let rd = (c - ro).normalize();
    lab::scene::intersect_object(&t, ro, rd, 10.0)
        .map(|(d, _)| ro + rd * d)
        .unwrap_or(c)
}

/// The worked triangle: the teapot's triangle nearest the worked point, in the node's space.
pub fn worked_triangle(w: &World) -> Triangle {
    static TRI: OnceLock<Triangle> = OnceLock::new();
    *TRI.get_or_init(|| {
        let p = bake_point(&w.scene) - NODE;
        // The teapot's triangle nearest that point.
        let mesh = w
            .meshes
            .iter()
            .find(|m| m.object == ids::TEAPOT)
            .expect("the teapot is baked");
        *mesh
            .triangles
            .iter()
            .min_by(|a, b| {
                let da = (bake::closest_point_on_triangle(&a.vtx, p) - p).length();
                let db = (bake::closest_point_on_triangle(&b.vtx, p) - p).length();
                da.total_cmp(&db)
            })
            .expect("the teapot has triangles")
    })
}

/// The worked triangle's descent from the root, alone in an empty octree.
pub fn descent(w: &World) -> &'static [bake::Descent] {
    static D: OnceLock<Vec<bake::Descent>> = OnceLock::new();
    D.get_or_init(|| {
        // The worked triangle plotted alone, recording every child box it tests on the way down.
        let mut v = bake::Voxelizer::begin_bake(world::SUBDIV, world::bounds());
        let mut trace = Vec::new();
        let tri = worked_triangle(w);
        let po2 = v.po2_bounds;
        v.plot_face(
            0,
            0,
            [0, 0, 0],
            &bake::Face {
                tri: &tri,
                albedo: Vec3::ONE,
                emission: Vec3::ZERO,
            },
            po2,
            &mut Some(&mut trace),
        );
        trace
    })
}

/// The worked leaf: the leaf of the worked triangle's descent nearest the worked point.
pub fn worked_leaf(w: &World) -> (Aabb, IVec3) {
    let p = bake_point(&w.scene) - NODE;
    let d = descent(w);
    // The leaf the triangle reaches nearest the worked point.
    let leaf = d
        .iter()
        .filter(|s| s.overlaps && s.level == world::SUBDIV)
        .min_by(|a, b| {
            (a.aabb.center() - p)
                .length()
                .total_cmp(&(b.aabb.center() - p).length())
        })
        .expect("the triangle reaches a leaf");
    let cell = w.probe.to_cell(leaf.aabb.center()).floor().as_ivec3();
    (leaf.aabb, cell)
}

/// The picked leaf (`cellX`, `cellY`, `cellZ`), or the demonstration's own.
pub fn picked_cell(state: &ShotState, fallback: IVec3) -> IVec3 {
    let p = IVec3::new(
        state.p("cellX").round() as i32,
        state.p("cellY").round() as i32,
        state.p("cellZ").round() as i32,
    );
    if p.min_element() < 0 {
        // No cell picked: the demonstration's own.
        fallback
    } else {
        p
    }
}

/// A leaf cell at or next to `p` (the nearest the octree has, searching a few cells).
pub fn nearest_leaf(probe: &Probe, p: IVec3) -> Option<(usize, IVec3)> {
    let mut best: Option<(i32, usize, IVec3)> = None;
    for dz in -3..=3 {
        for dy in -3..=3 {
            for dx in -3..=3 {
                // Search a 7 x 7 x 7 neighbourhood for the nearest point that falls in a leaf.
                let q = p + IVec3::new(dx, dy, dz);
                if q.min_element() < 0 || q.cmpge(probe.octree_size).any() {
                    continue;
                }
                if let Some(c) = probe.find_leaf(q) {
                    let d = dx * dx + dy * dy + dz * dz;
                    if best.is_none_or(|b| d < b.0) {
                        best = Some((d, c, q));
                    }
                }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

/// The light demonstration's worked floor cell: in the sphere's shadow from the default omni light.
pub const LIGHT_POINT: Vec3 = Vec3::new(-2.3, 0.0, -0.66);
/// The bounce's worked floor cell, near the red wall.
pub const BOUNCE_POINT: Vec3 = Vec3::new(-2.45, 0.0, 0.9);

/// The extra omni light's position.
pub fn omni_position(state: &ShotState) -> Vec3 {
    Vec3::new(state.p("lightX"), state.p("lightHeight"), state.p("lightZ"))
}

/// The lights of a shot: the panel, and the omni light when it is on.
pub fn shot_lights(state: &ShotState, w: &World) -> Vec<light::Light> {
    let mut l = vec![w.lights[0]];
    if state.p("extraLight") > 0.5 {
        l.push(world::omni_light(&w.probe, omni_position(state)));
    }
    l
}

/// The worked pixel: a point on the sphere, `pixelAzimuth` degrees round from
/// the direction of the red wall (-x) toward +z, `pixelElevation` up. At the
/// default, 60, it faces the sphere camera (demos/presets/sphere-camera.toml),
/// still turned toward the red wall; at 0 it would face away from it.
pub fn pixel_point(state: &ShotState, scene: &Scene) -> (Vec3, Vec3) {
    let s = scene.records()[ids::SPHERE];
    let c = Vec3::from(s.world_center);
    let r = s.world_extent[0];
    let az = state.p("pixelAzimuth").to_radians();
    let el = state.p("pixelElevation").to_radians();
    // The pixel's normal from its azimuth and elevation, on the sphere's surface.
    let n = Vec3::new(-az.cos() * el.cos(), el.sin(), az.sin() * el.cos());
    (c + n * r, n)
}

/// The camera the worked pixel is seen from: the shot's.
fn eye(content: &FrameContent) -> Vec3 {
    Vec3::from(content.uniforms.camera.position)
}

// ---------------------------------------------------------------------------
// The frame.

fn objects_for(state: &ShotState, statics: &Statics, demo: Demo) -> Vec<lab::layout::ObjectData> {
    let mut objects = statics.scene.records();
    objects[ids::SPHERE].albedo_roughness[3] = state.p("sphereRoughness");
    if demo == Demo::Dynamic {
        objects[ids::TEAPOT] = world::teapot_at(state.p("dynamicX"));
    }
    objects
}

pub fn build_frame(
    state: &ShotState,
    statics: &Statics,
    viewport: [f32; 2],
    pixel_scale: f32,
    time: f32,
) -> FrameContent {
    let demo = Demo::of(state.demo);
    let objects = objects_for(state, statics, demo);
    let lighting = statics.scene.lighting;
    let camera = state.camera.camera_data(viewport);
    let uniforms = FrameUniforms {
        camera,
        light_center_radiance: lighting
            .light
            .center
            .extend(lighting.light.radiance)
            .to_array(),
        light_axis_u: lighting.light.axis_u.extend(0.0).to_array(),
        light_axis_v: lighting.light.axis_v.extend(0.0).to_array(),
        light_color: lighting.light.color.extend(1.0).to_array(),
        ambient_color: lighting.ambient.extend(1.0).to_array(),
        floor_params: [
            objects[ids::FLOOR].albedo_roughness[3],
            lighting.f0,
            0.0,
            1.0,
        ],
        overlay_params: [lighting.exposure, pixel_scale, time, 0.0],
        // The panel would hide the room from a camera above it (the slices).
        counts: [
            objects.len() as u32,
            ids::FLOOR as u32,
            0,
            if state.view_camera().pitch > 60.0 || state.p("octreeLevel") >= 0.0 {
                // A camera from above (or the octree's levels) hides the panel, which would cover the room.
                1 << ids::PANEL
            } else {
                0
            },
        ],
        view_params: [1.0, 0.0, 0.0, 0.0],
    };
    let mut content = FrameContent::new(objects, uniforms);
    let w = world::world();
    match demo {
        Demo::Room => room_demo(state, &mut content),
        Demo::Bounds => bounds_demo(state, w, &mut content),
        Demo::Octree => octree_demo(state, w, &mut content),
        Demo::Cells => cells_demo(state, w, &mut content),
        Demo::Field => field_demo(state, w, &mut content),
        Demo::Light => light_demo(state, w, &mut content),
        Demo::Bounce => bounce_demo(state, w, &mut content),
        Demo::Mips => mips_demo(state, w, &mut content),
        Demo::Dynamic => dynamic_demo(state, &mut content),
        Demo::Pixel => pixel_demo(state, w, &mut content),
        Demo::Cost => cost_demo(state, viewport, &mut content),
        Demo::Compose => compose_demo(state, w, &mut content),
    }
    if demo != Demo::Dynamic {
        shared_overlays(state, w, &mut content);
    }
    content
}

/// What any demonstration can turn on: the box and the cells of a level.
fn shared_overlays(state: &ShotState, w: &World, content: &mut FrameContent) {
    let show = state.p("showBox");
    if show > 0.0 {
        // The probe's box, then (as boundsStep grows) the power-of-two cube and the cells per axis.
        let b = world::bounds();
        wire_box(content, b.position + NODE, b.size, palette::AABB, show, 2.0);
        let step = state.p("boundsStep");
        if step > 0.0 {
            let po2 = w.voxelizer.po2_bounds;
            wire_box(
                content,
                po2.position + NODE,
                po2.size,
                palette::OBB,
                (show * step).min(1.0) * 0.8,
                1.5,
            );
            label(
                content,
                state,
                po2.position + NODE + po2.size * Vec3::new(0.5, 1.0, 0.0),
                tr_with(
                    "demos-po2_cube",
                    lab::args!(side = format!("{:.1}", po2.size.x)),
                ),
                palette::OBB,
            );
        }
        if step > 1.0 {
            let s = w.probe.octree_size;
            label(
                content,
                state,
                b.position + NODE + b.size * Vec3::new(0.5, 0.0, 1.0),
                tr_with(
                    "demos-cells_per_axis",
                    lab::args!(
                        x = s.x,
                        y = s.y,
                        z = s.z,
                        size = format!("{:.0}", 100.0 / w.probe.to_cell_scale)
                    ),
                ),
                palette::AABB,
            );
        }
    }
    let level = state.p("octreeLevel").round() as i32;
    if level >= 0 {
        draw_level(state, w, content, level as usize);
    }
}

/// The cells of one level as points sized to their cells, coloured by `cellView`.
fn draw_level(state: &ShotState, w: &World, content: &mut FrameContent, level: usize) {
    let probe = &w.probe;
    let view = state.p("cellView").round() as i32;
    let cut = state.p("cutHeight");
    let settings = light_settings(state);
    let lit = if view == 4 || view == 5 {
        Some(world::lit_for(&settings))
    } else {
        None
    };
    let omni = if view == 5 && state.p("extraLight") > 0.5 {
        Some(world::direct_with_omni(omni_position(state)))
    } else {
        None
    };
    let half = 0.5 * (1 << (depth(probe) - level)) as f32 / probe.to_cell_scale;
    // Cells wider than 12 cm are drawn as wire boxes, so the coarse levels do not hide the room.
    let boxes = 2.0 * half > 0.12;
    let mut points = Vec::new();
    for cell in probe.level_range(level) {
        // Each cell of the level below the cut, coloured by the view chosen.
        let d = probe.data[cell];
        let p = cell_center(probe, level, d.pos());
        if p.y > cut {
            continue;
        }
        let color = match view {
            // Views: coverage, normal, emission, the light texture, direct light; albedo by default.
            1 => alpha_color(d.albedo().w),
            2 => unit_color(d.normal() * 0.5 + Vec3::splat(0.5)),
            3 => light_color(d.emission()),
            4 => {
                let lit = lit.as_ref().unwrap();
                let mip = probe.mip_count() - 1 - level;
                light_color(lit.texture.texel(mip, d.pos()).truncate() * settings.dynamic_range)
            }
            5 => light_color(match &omni {
                Some(o) if level == depth(probe) => o[cell],
                _ => lit.as_ref().unwrap().direct[cell],
            }),
            _ => unit_color(d.albedo().truncate()),
        };
        if boxes {
            // Coarse cells as wire boxes (albedo shown as coverage), fine ones as balls.
            let (min, size) = cell_box(probe, level, d.pos());
            let c = if view == 0 {
                alpha_color(d.albedo().w)
            } else {
                color
            };
            wire_box(content, min, size, c, 0.75, 1.2);
        } else {
            points.push((p, half * 0.9, color));
        }
    }
    balls(content, &points, 1.0);
}

/// The worked element's mark: a ring about it and its label.
fn mark(content: &mut FrameContent, state: &ShotState, p: Vec3, r: f32) {
    mark_text(content, state, p, r, tr("demos-worked_label"));
}

/// The worked pixel's mark: the same ring, labelled "worked pixel".
fn mark_pixel(content: &mut FrameContent, state: &ShotState, p: Vec3, r: f32) {
    mark_text(content, state, p, r, tr("demos-worked_pixel_label"));
}

/// A ring and a label about `p`.
fn mark_text(content: &mut FrameContent, state: &ShotState, p: Vec3, r: f32, text: &str) {
    circle(content, p, r, palette::SELECTED, 1.0);
    label(
        content,
        state,
        p + Vec3::Y * (r + 0.05),
        text.into(),
        palette::SELECTED,
    );
}

// ---------------------------------------------------------------------------
// Chapter 1: the room and the settings.

fn room_demo(state: &ShotState, content: &mut FrameContent) {
    let rows = vec![
        row(
            tr("demos-voxelgi_shown"),
            format!("{:.2}", state.p("voxelgiMix")),
            palette::text(),
        ),
        row(
            tr("demos-renderer"),
            tr("demos-forward_plus"),
            palette::THEME_ACCENT,
        ),
        row("size", "20 x 20 x 20 m", palette::AABB),
        row(tr("demos-lab_box"), "6.4 x 3.2 x 6.4 m", palette::AABB),
        row("subdiv", "128", palette::AABB),
        row("dynamic_range", "2.0", palette::INCIDENT),
        row("energy", "1.0", palette::INCIDENT),
        row("bias / normal_bias", "1.5 / 0.0", palette::VIEW),
        row("propagation", "0.5", palette::INCIDENT),
        row("use_two_bounces", "true", palette::INCIDENT),
        row("interior", "false", palette::VIEW),
        row(
            "voxel_gi/quality",
            if state.p("quality") > 0.5 {
                tr("demos-quality_high")
            } else {
                tr("demos-quality_low")
            },
            palette::VIEW,
        ),
        row(
            "gi/use_half_resolution",
            if state.p("giHalfResolution") > 0.5 {
                "true"
            } else {
                "false"
            },
            palette::VIEW,
        ),
    ];
    content.readout = Some(readout(
        tr("demos-settings"),
        tr("demos-settings_subtitle"),
        lit_rows(state, rows),
    ));
}

// ---------------------------------------------------------------------------
// Chapter 8: what it costs, and what Godot does about it.

/// The room with what its VoxelGI costs, counted (cost.rs): an update's
/// dispatches over the cells, and a frame's pixels and cone steps.
fn cost_demo(state: &ShotState, viewport: [f32; 2], content: &mut FrameContent) {
    let c = super::cost::costs(state);
    let half = state.p("giHalfResolution") > 0.5;
    let (w, h) = if half {
        (
            (viewport[0] as u32 / 2).max(1),
            (viewport[1] as u32 / 2).max(1),
        )
    } else {
        (viewport[0] as u32, viewport[1] as u32)
    };
    let high = state.p("quality") > 0.5;
    let (cones, steps) = if high {
        (6, c.high_steps)
    } else {
        (4, c.low_steps)
    };
    let every = state.p("giRelightEachFrame") > 0.5;
    let rows = vec![
        row(
            tr("demos-cost_light_passes"),
            if every {
                tr("demos-cost_every_frame")
            } else {
                tr("demos-cost_on_change")
            },
            palette::INCIDENT,
        ),
        row(
            tr("demos-cost_dispatches"),
            tr_with(
                "demos-cost_dispatches_value",
                lab::args!(count = c.dispatches, passes = c.passes),
            ),
            palette::INCIDENT,
        ),
        row(
            tr("demos-cost_workgroups"),
            format!("{}", c.workgroups),
            palette::INCIDENT,
        ),
        row(
            tr("demos-cost_leaves"),
            format!("{}", c.leaves),
            palette::AABB,
        ),
        row(
            tr("demos-cost_cells"),
            format!("{} / {}", c.cells, c.texels),
            palette::AABB,
        ),
        row(tr("demos-cost_pixels"), format!("{w} x {h}"), palette::VIEW),
        row(
            tr("demos-cost_cones"),
            format!("{cones} x {steps} = {}", cones * steps),
            palette::VIEW,
        ),
        row(
            tr("demos-cost_spec"),
            format!(
                "{} / {} / {}",
                c.spec_steps[0], c.spec_steps[1], c.spec_steps[2]
            ),
            palette::VIEW,
        ),
    ];
    content.readout = Some(readout(
        tr("demos-cost"),
        tr("demos-cost_subtitle"),
        lit_rows(state, rows),
    ));
    // The sorted cells, each level one run (the first leaf marked), for the story.
    if state.shows_image("cellArray") {
        let probe = &world::world().probe;
        content.images.push((
            "cellArray".into(),
            cell_array_inset(probe, probe.level_offset(probe.leaf_level())),
        ));
    }
}

/// With `costSplit`, the cost demonstration's two views from one camera: the
/// frame at full resolution on the left, as the values set it on the right.
pub fn panes(state: &ShotState) -> Vec<lab::investigation::Pane> {
    if Demo::of(state.demo) != Demo::Cost || state.p("costSplit") < 0.5 {
        return Vec::new();
    }
    let mut left = state.clone();
    left.set("giHalfResolution", 0.0);
    let right = if state.p("giHalfResolution") > 0.5 {
        tr("demos-cost_half")
    } else {
        tr("demos-cost_full")
    };
    vec![
        lab::investigation::Pane {
            state: left,
            title: Some(tr("demos-cost_full").to_string()),
        },
        lab::investigation::Pane {
            state: state.clone(),
            title: Some(right.to_string()),
        },
    ]
}

// ---------------------------------------------------------------------------
// Chapter 8: the composite.

fn compose_demo(state: &ShotState, w: &World, content: &mut FrameContent) {
    let e = eye(content);
    let (p, n, _cones, amb, spec) = pixel_cones(state, w, e);
    let lighting = w.scene.lighting;
    let v = (e - p).normalize();
    let r = lab::scene::reflect(-v, n);
    // The environment's light, replaced by VoxelGI's by its coverage times the mix.
    let env_amb = lab::scene::environment_radiance(&lighting, n);
    let env_ref = sky_reflection(&lighting, r, state.p("sphereRoughness"));
    let mix = state.p("voxelgiMix");
    let ambient = env_amb.lerp(amb.truncate(), amb.w * mix);
    let reflection = env_ref.lerp(spec.truncate(), spec.w * mix);
    let s = w.scene.records()[ids::SPHERE];
    let albedo = Vec3::new(
        s.albedo_roughness[0],
        s.albedo_roughness[1],
        s.albedo_roughness[2],
    );
    let nv = n.dot(v).max(1e-4);
    let env = lab::scene::env_brdf_approx(0.04, state.p("sphereRoughness"), nv);
    if state.p("workedPixel") > 0.5 {
        ball(content, p, 0.02, palette::SELECTED, 1.0);
        content.points.push(("pixel.point".into(), p));
    }
    let rows = vec![
        row(tr("demos-env_ambient"), v3(env_amb), palette::text_dim()),
        row(tr("demos-voxelgi_ambient"), v4(amb), palette::INCIDENT),
        row(tr("demos-mixed_ambient"), v3(ambient), palette::INCIDENT),
        row(
            tr("demos-times_albedo"),
            v3(ambient * albedo),
            palette::AABB,
        ),
        row(tr("demos-env_reflection"), v3(env_ref), palette::text_dim()),
        row(tr("demos-voxelgi_reflection"), v4(spec), palette::REFLECTED),
        row(
            tr("demos-mixed_reflection"),
            v3(reflection),
            palette::REFLECTED,
        ),
        row(
            tr("demos-times_brdf"),
            format!("{} (x {env:.3})", v3(reflection * env)),
            palette::REFLECTED,
        ),
    ];
    content.readout = Some(readout(
        tr("demos-compose"),
        tr("demos-compose_subtitle"),
        lit_rows(state, rows),
    ));
}

/// voxelgiSkyReflection (shaders/voxelgi_shading.wgsl): the lab's sky
/// averaged over nine directions spread by the roughness.
pub fn sky_reflection(lighting: &lab::scene::Lighting, r: Vec3, roughness: f32) -> Vec3 {
    let v0 = if r.y.abs() > 0.999 {
        Vec3::X
    } else {
        Vec3::Y
    };
    // The sky around the reflection, a 3 x 3 spread widened by roughness, averaged.
    let t = v0.cross(r).normalize();
    let b = r.cross(t);
    let mut sum = Vec3::ZERO;
    for i in -1..=1 {
        for j in -1..=1 {
            sum += lab::scene::environment_radiance(
                lighting,
                (r + (t * i as f32 + b * j as f32) * roughness).normalize(),
            );
        }
    }
    sum / 9.0
}

/// The scene shading's derived values (gShading's `{@ derived}` members).
pub fn shader_data(block: &mut lab::shader_data::Block, state: &ShotState) {
    let w = world::world();
    let inst = world::instance(&w.probe, &LightSettings::default(), false);
    block.set("toCellOrigin", inst.to_cell_origin.to_array());
    block.set("toCellScale", inst.to_cell_scale);
    block.set("bounds", inst.bounds.to_array());
    // The scene node's settings (at their defaults, the instance's).
    block.set(
        "dynamicRange",
        state.p("giDynamicRange") * state.p("giEnergy"),
    );
    block.set("exposureNormalization", inst.exposure_normalization);
    block.set("bias", state.p("giBias"));
    block.set("normalBias", state.p("giNormalBias"));
    block.set("mipCount", w.probe.mip_count() as f32);
    block.set("halfResolution", state.p("giHalfResolution"));
    // The extra omni light, in metres, for the scene pass's direct light.
    let omni = world::omni_light(&w.probe, omni_position(state));
    block.set("omniPosition", omni_position(state).to_array());
    block.set("omniOn", state.p("extraLight"));
    block.set("omniColor", (omni.color * omni.energy).to_array());
    block.set("omniRange", world::OMNI_RANGE);
    block.set("omniAttenuation", omni.attenuation);
    // The teapot's GI mode is Dynamic in the dynamic demonstration.
    let dynamic = world::bake_of(state) == world::Bake::DynamicTeapot;
    block.set(
        "dynamicObject",
        if dynamic {
            lab::scene::ids::TEAPOT as f32 + 1.0
        } else {
            0.0
        },
    );
}
