//! The viewer without a window, for `--snapshot` pages: a feature's (src/feature/: each step it takes), and
//! the viewer's own (its first demonstration, the timeline playing or paused, the free camera, the layout).

use super::*;

mod remote;
pub use remote::snapshot_remote;

/// The viewer offscreen, as a PNG (`home --snapshot --page viewer`): the
/// current investigation's first demonstration with its dock, or, with
/// `options.timeline`, the timeline playing at `options.start_frame` with its
/// bar; `demo` (a key) chooses the demonstration. No window opens and no
/// sound plays.
pub fn snapshot(options: ViewerOptions, demo: Option<&str>, png: &std::path::Path) -> Result<()> {
    snapshot_page(options, demo, None, png)
}

/// The values a demonstration's page spec names, by key.
type PageValues = Vec<(String, serde_json::Value)>;

/// A demonstration's page spec `key?<value>=<json>&…`: the key and the values to set after the viewer has
/// settled, as the dock's sliders would (`home --snapshot … --page viewer:<demo>?quality=1`).
fn split_values(spec: &str) -> Result<(Option<&str>, PageValues)> {
    let Some((demo, query)) = spec.split_once('?') else {
        return Ok((Some(spec).filter(|s| !s.is_empty()), Vec::new()));
    };
    let mut values = Vec::new();
    for token in query.split('&').filter(|token| !token.is_empty()) {
        let (key, raw) = token
            .split_once('=')
            .ok_or_else(|| anyhow::anyhow!("`{token}` is not <value>=<json>"))?;
        let value = serde_json::from_str(raw)
            .unwrap_or_else(|_| serde_json::Value::String(raw.to_string()));
        values.push((key.to_string(), value));
    }
    Ok((Some(demo).filter(|s| !s.is_empty()), values))
}

/// A 2D scene a snapshot pauses the timeline on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PausedPage {
    /// The first 2D scene with a diagram, its panel zoomed in (`--page viewer-diagram`).
    Diagram,
    /// The first sources card (`--page viewer-sources`).
    Sources,
}

/// How many frames an offscreen viewer settles before a still is read (the RPC session opens the same way).
pub(super) const SETTLE_FRAMES: usize = 16;

/// `frames` frames of an offscreen viewer drawn into `buffer`, each half a
/// second after the one before (at 60 fps), so what eases in has settled.
pub(super) fn settle(app: &mut App, buffer: &wgpu::Buffer, frames: usize) -> Result<()> {
    for _ in 0..frames {
        app.render(Some(buffer))?;
        app.frames += 30;
    }
    Ok(())
}

/// The viewer without a window, on `demo` (its key) or the first
/// demonstration, its scene loaded: for a snapshot.
pub(super) fn offscreen_app(
    options: ViewerOptions,
    demo: Option<&str>,
) -> Result<(App, Gpu, [u32; 2])> {
    let gpu = Gpu::new(gpu::instance(None), None)?;
    let (app, size) = load_app(gpu.clone(), options, demo)?;
    Ok((app, gpu, size))
}

/// The viewer without a window, on `demo` (its key) or the first demonstration, on `gpu` (the RPC session
/// keeps one device; a snapshot makes its own): its scene loaded, the clocks ready. The caller settles it.
pub(super) fn load_app(
    gpu: Gpu,
    options: ViewerOptions,
    demo: Option<&str>,
) -> Result<(App, [u32; 2])> {
    let size = [options.width.max(64), options.height.max(64)];
    let mut app = App::new(ViewerOptions {
        audio: None,
        ..options
    })?;
    app.intro = None;
    app.fixed_dt = Some(1.0 / 60.0);
    if let Some(key) = demo {
        let demo = *investigation::current()
            .demos()
            .iter()
            .find(|d| d.key() == key)
            .ok_or_else(|| anyhow::anyhow!("no demonstration `{key}`"))?;
        let _ = app.send(Msg::new(Source::Script, Change::SetDemo(demo)));
    }
    let scene = investigation::current().demo_scene(app.model.shot().demo);
    let mut renderer = Loading::start(investigation::current(), gpu, scene, size).wait()?;
    renderer.ui_scale = app.options.ui_scale;
    app.renderer = Some(renderer);
    // The scene is loaded: the clocks start now, as the windowed viewer's do.
    app.last_tick = std::time::Instant::now();
    Ok((app, size))
}

/// The viewer offscreen on a feature's tab (src/feature/), as its homepage button opens it, at a snapshot page
/// of it (`home --snapshot … --page <page>[:<args>]`): on the demonstration the page names, each step the
/// feature takes rendered, until it is done.
pub fn snapshot_feature(
    options: ViewerOptions,
    feature: &'static dyn crate::feature::Feature,
    page: &str,
    args: Option<&str>,
    png: &std::path::Path,
) -> Result<()> {
    use crate::feature::Snapshot;
    use crate::readback::{read_rgba, readback_buffer, write_png};
    // A feature with no tab (the performance panel's) opens on the viewer's first.
    let tab = feature.label().map(|_| DockTab(feature.id()));
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions { tab, ..options },
        feature.snapshot_demo(page, args),
    )?;
    anyhow::ensure!(
        app.features.feature(feature.id()).is_some(),
        "{} has no {}",
        investigation::current().title(),
        feature.id()
    );
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    let mut step = 0;
    let shown = loop {
        let mut next = Ok(Snapshot::Done(String::new()));
        app.with_features(|features, host| {
            if let Some(state) = features.state_mut(feature.id()) {
                next = state.snapshot(page, args, step, host);
            }
        });
        match next? {
            Snapshot::Render => app.render(Some(&buffer))?,
            Snapshot::Settle => settle(&mut app, &buffer, 1)?,
            Snapshot::Done(shown) => break shown,
        }
        step += 1;
    };
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    eprintln!(
        "viewer {}: {} ({}x{}){}",
        feature.id(),
        png.display(),
        size[0],
        size[1],
        if shown.is_empty() {
            String::new()
        } else {
            format!("; {shown}")
        }
    );
    Ok(())
}

/// The viewer offscreen with the free camera on (`home --snapshot … --page
/// viewer-free[:<demo>]`): the scene from beside the main camera, which is
/// drawn with its view cone, and the main camera's own view in a corner.
pub fn snapshot_free(
    options: ViewerOptions,
    demo: Option<&str>,
    png: &std::path::Path,
) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    let (mut app, gpu, size) = offscreen_app(options, demo)?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    app.script(Change::ToggleFreeCamera);
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 8)?;
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    let free = app.render_state().free_camera;
    eprintln!(
        "viewer free camera: {} ({}x{}); {:?}, free camera yaw {:.0} pitch {:.0} distance {:.1}, main view {:?}",
        png.display(),
        size[0],
        size[1],
        app.model.shot().demo,
        free.yaw,
        free.pitch,
        free.distance,
        app.renderer().last_main_view
    );
    Ok(())
}

/// The viewer offscreen with its windows moved by the pointer (`home --snapshot X.png --page
/// viewer-layout`), as a user moves them (src/ui/windows.rs): the Panel window's title bar dragged off its
/// edge into the viewport (it floats there), the Controls window's top edge dragged 120 points up, and the
/// Panel window dragged back to the right edge (docked again) and then away once more. The layout is
/// written to X.toml (a settings file), not to the user's settings.
pub fn snapshot_layout(options: ViewerOptions, png: &std::path::Path) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    use crate::ui::windows::WindowId;
    let settings = png.with_extension("toml");
    let _ = std::fs::remove_file(&settings);
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions {
            settings: Some(settings.clone()),
            layout: Default::default(),
            ..options
        },
        None,
    )?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 3)?;
    let before = app.renderer().frame_layout();
    let mut steps = Vec::new();
    // The panel's title bar into the viewport: it floats where it is dropped.
    if let Some(panel) = before.window(WindowId::Panel) {
        let grab = panel.title.left_center() + egui::vec2(60.0, 0.0);
        drag(&mut app, &buffer, grab, before.viewport.center())?;
        let l = app.renderer().frame_layout();
        steps.push(format!(
            "panel dropped in the viewport: {:?}, viewport {:.0} wide",
            l.window(WindowId::Panel).map(|w| w.dock),
            l.viewport.width()
        ));
    }
    // The controls' top edge up.
    if let Some(controls) = app.renderer().frame_layout().window(WindowId::Controls) {
        let edge = egui::pos2(
            controls.frame.center().x,
            controls.frame.min.y - crate::ui::windows::GAP / 2.0,
        );
        drag(&mut app, &buffer, edge, edge - egui::vec2(0.0, 120.0))?;
    }
    // The panel back to the right edge (docked), then into the viewport again for the picture.
    if let Some(panel) = app.renderer().frame_layout().window(WindowId::Panel) {
        let l = app.renderer().frame_layout();
        let grab = panel.title.left_center() + egui::vec2(60.0, 0.0);
        drag(
            &mut app,
            &buffer,
            grab,
            egui::pos2(l.area.max.x - 10.0, l.area.center().y),
        )?;
        let l = app.renderer().frame_layout();
        steps.push(format!(
            "panel dropped at the right edge: {:?}",
            l.window(WindowId::Panel).map(|w| w.dock)
        ));
        if let Some(panel) = l.window(WindowId::Panel) {
            let grab = panel.title.left_center() + egui::vec2(60.0, 0.0);
            drag(&mut app, &buffer, grab, grab - egui::vec2(500.0, -120.0))?;
        }
    }
    settle(&mut app, &buffer, 16)?;
    let after = app.renderer().frame_layout();
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    let saved = std::fs::read_to_string(&settings)
        .map(|t| {
            t.lines()
                .filter(|l| l.starts_with("viewer_window_"))
                .collect::<Vec<_>>()
                .join("; ")
        })
        .unwrap_or_else(|e| format!("{e:#}"));
    let presets = layout_presets(&mut app, (&gpu, &buffer, size), png, &settings)?;
    eprintln!(
        "viewer layout: {} ({}x{}); before: {}; {}; after: {}; saved to {}: {saved}; {presets}",
        png.display(),
        size[0],
        size[1],
        describe_windows(&before),
        steps.join("; "),
        describe_windows(&after),
        settings.display()
    );
    Ok(())
}

/// After `snapshot_layout`'s drags: each task layout of the Windows menu shown and written beside `png`
/// (`X-<preset>.png`), then Custom; what each shows, whether the settings file stayed as the drags left it,
/// and whether Custom brought the dragged layout back.
fn layout_presets(
    app: &mut App,
    (gpu, buffer, size): (&Gpu, &wgpu::Buffer, [u32; 2]),
    png: &std::path::Path,
    settings: &std::path::Path,
) -> Result<String> {
    use crate::readback::{read_rgba, write_png};
    let written = std::fs::read_to_string(settings).unwrap_or_default();
    let dragged = app.model.layout();
    let mut report = Vec::new();
    for preset in crate::ui::windows::Preset::ALL {
        app.script(Change::LayoutPreset(Some(preset)));
        settle(app, buffer, 4)?;
        let path = png.with_file_name(format!(
            "{}-{}.png",
            png.file_stem().and_then(|s| s.to_str()).unwrap_or("layout"),
            preset.key()
        ));
        write_png(
            &path,
            size[0],
            size[1],
            &read_rgba(&gpu.device, &gpu.queue, buffer, size),
        )?;
        let l = app.renderer().frame_layout();
        report.push(format!(
            "{}: tab {}, viewport {:.0}x{:.0}",
            preset.key(),
            app.model.tab().0,
            l.viewport.width(),
            l.viewport.height()
        ));
    }
    let kept = std::fs::read_to_string(settings).unwrap_or_default() == written;
    app.script(Change::LayoutPreset(None));
    let back = app.model.layout() == dragged;
    report.push(format!(
        "settings file {}; Custom {}",
        if kept {
            "unchanged"
        } else {
            "changed"
        },
        if back {
            "brought the dragged layout back"
        } else {
            "did not bring it back"
        }
    ));
    Ok(report.join("; "))
}

/// The viewer's camera driven offscreen through its own input handlers (`home --snapshot X.png --page
/// viewer-camera`), each mode checked: a left drag orbits about the target; a Shift-left drag pans it; the
/// right button held flies (a drag turns the view about the eye; W moves along the view, E up and Q down the
/// world's Y; the wheel sets the fly speed, not the distance). Fails, naming the check, when one does not
/// hold; the picture is the camera where the checks left it.
pub fn snapshot_camera(options: ViewerOptions, png: &std::path::Path) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions {
            settings: None,
            ..options
        },
        None,
    )?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 2)?;
    let vp = app.renderer().frame_layout().viewport_px();
    let center = Vec2::new((vp[0] + vp[2] / 2) as f32, (vp[1] + vp[3] / 2) as f32);
    let mut checks: Vec<String> = Vec::new();
    let check = camera_check;
    let before = app.model.shot().camera;
    camera_drag(
        &mut app,
        (&buffer, center),
        MouseButton::Left,
        Vec2::new(120.0, 0.0),
    )?;
    let orbit = app.model.shot().camera;
    check(
        &mut checks,
        orbit.target == before.target
            && (orbit.yaw - before.yaw).abs() > 10.0
            && (orbit.distance - before.distance).abs() < 1e-4,
        format!(
            "left drag orbits: yaw {:.1} → {:.1}, target kept",
            before.yaw, orbit.yaw
        ),
    )?;
    app.input.set_modifiers(egui::Modifiers::SHIFT);
    camera_drag(
        &mut app,
        (&buffer, center),
        MouseButton::Left,
        Vec2::new(120.0, 60.0),
    )?;
    app.input.set_modifiers(egui::Modifiers::NONE);
    let pan = app.model.shot().camera;
    let moved = (glam::Vec3::from(pan.target) - glam::Vec3::from(orbit.target)).length();
    check(
        &mut checks,
        pan.yaw == orbit.yaw && pan.pitch == orbit.pitch && moved > 0.1,
        format!("Shift-left drag pans: target moved {moved:.2} m, view kept"),
    )?;
    check_flying(&mut app, (&buffer, center), pan, &mut checks)?;
    settle(&mut app, &buffer, 4)?;
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    eprintln!(
        "viewer camera: {} ({}x{}); every check held: {}",
        png.display(),
        size[0],
        size[1],
        checks.join("; ")
    );
    Ok(())
}

/// Fly: the right button held over the viewport (`center`, from the camera `pan`): a drag turns the view about
/// the eye; W, E, and Q fly along the view and the world's Y; the wheel sets the speed; released, W no longer
/// moves the camera.
fn check_flying(
    app: &mut App,
    (buffer, center): (&wgpu::Buffer, Vec2),
    pan: crate::camera::OrbitCamera,
    checks: &mut Vec<String>,
) -> Result<()> {
    let check = camera_check;
    // Fly: the right button held over the viewport.
    app.cursor_moved(center);
    app.render(Some(buffer))?;
    app.mouse_button(MouseButton::Right, true);
    let eye = pan.eye();
    for k in 1..=5 {
        app.cursor_moved(center + Vec2::new(16.0 * k as f32, 0.0));
        app.render(Some(buffer))?;
    }
    let look = app.model.shot().camera;
    check(
        checks,
        look.eye().distance(eye) < 1e-3 && (look.yaw - pan.yaw).abs() > 5.0,
        format!(
            "right drag turns the view about the eye: yaw {:.1} → {:.1}, eye kept",
            pan.yaw, look.yaw
        ),
    )?;
    let a = app.model.shot().camera;
    let w = hold_key(app, buffer, KeyCode::KeyW)?;
    let (forward, _) = a.forward_right();
    let step = w.eye() - a.eye();
    check(
        checks,
        step.length() > 1e-3 && step.normalize().dot(forward) > 0.999 && w.yaw == a.yaw,
        format!("W flies along the view: {:.3} m", step.length()),
    )?;
    let e = hold_key(app, buffer, KeyCode::KeyE)?;
    let up = e.eye() - w.eye();
    check(
        checks,
        up.y > 1e-3 && up.x.abs() < 1e-5 && up.z.abs() < 1e-5,
        format!(
            "E flies up the world's Y: {:.3} m (pitch {:.1}°)",
            up.y, e.pitch
        ),
    )?;
    let q = hold_key(app, buffer, KeyCode::KeyQ)?;
    let down = q.eye() - e.eye();
    check(
        checks,
        down.y < -1e-3 && down.x.abs() < 1e-5 && down.z.abs() < 1e-5,
        format!("Q flies down the world's Y: {:.3} m", down.y),
    )?;
    let speed = app.input.fly_speed();
    app.wheel(3.0);
    check(
        checks,
        app.input.fly_speed() > speed && app.model.shot().camera.distance == q.distance,
        format!(
            "the wheel while flying sets the speed: {speed:.2} → {:.2} m/s, distance kept",
            app.input.fly_speed()
        ),
    )?;
    app.mouse_button(MouseButton::Right, false);
    // Released, the keys and the wheel are the viewer's again.
    app.input.key_state(KeyCode::KeyW, true);
    app.render(Some(buffer))?;
    app.input.focus_lost();
    check(
        checks,
        app.model.shot().camera.eye().distance(q.eye()) < 1e-4,
        "after the right button is let go, W no longer moves the camera".into(),
    )?;
    Ok(())
}

/// The viewer offscreen with its Scene window open (`home --snapshot X.png --page
/// viewer-scene[:<entity>][@move|rotate|scale]`): the entity (its `Entity::id`, `object.teapot`; by default
/// the first that moves) selected, and its gizmo's handle dragged by the pointer as a user drags it (the
/// first arrow, the ring, or the scale handle), then the pointer left over the handle, lit.
pub fn snapshot_scene(
    options: ViewerOptions,
    entity: Option<&str>,
    mode: crate::gizmo::Mode,
    png: &std::path::Path,
) -> Result<()> {
    use crate::gizmo::Mode;
    use crate::readback::{read_rgba, readback_buffer, write_png};
    use crate::ui::windows::WindowId;
    let mut layout = crate::config::ViewerLayout::default();
    layout.window_mut(WindowId::Scene).collapsed = false;
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions {
            layout,
            settings: None,
            ..options
        },
        None,
    )?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 2)?;
    let entities = crate::entity::list(app.model.shot(), &app.renderer().statics);
    let chosen = pick_entity(&entities, entity)?;
    app.script(Change::Select(Some(chosen.id.clone())));
    app.script(Change::SetGizmo(mode));
    settle(&mut app, &buffer, 2)?;
    // The handle's place on screen, in window pixels.
    let vp = app.renderer().frame_layout().viewport_px();
    let origin = Vec2::new(vp[0] as f32, vp[1] as f32);
    let values = |app: &App| {
        chosen
            .position
            .iter()
            .flatten()
            .chain(&chosen.yaw)
            .chain(&chosen.scale)
            .map(|k| {
                format!(
                    "{k} {:.2}",
                    app.model.shot().try_get(k).map_or(f32::NAN, |v| v.f32())
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let before = values(&app);
    let mut dragged = String::from("no gizmo (it does not move, or is off screen)");
    let probe = origin + Vec2::new(vp[2] as f32, vp[3] as f32) * 0.5;
    if let Some((shape, _, _)) = app.gizmo_shape(probe) {
        // The drag: around the ring to rotate, outward from the scale handle to scale, else along the first arrow.
        let (grab, to) = match (mode, chosen.yaw.is_some()) {
            (Mode::Rotate, true) => (shape.ring[0], shape.ring[6]),
            (Mode::Scale, true) => (
                shape.scale,
                shape.center + (shape.scale - shape.center) * 1.5,
            ),
            _ => {
                let tip = shape.tips[0].unwrap_or(shape.center + Vec2::X * 80.0);
                let grab = shape.center.lerp(tip, 0.6);
                (grab, grab + (tip - shape.center) * 0.5)
            }
        };
        let (grab, to) = (origin + grab, origin + to);
        app.cursor_moved(grab);
        app.render(Some(&buffer))?;
        let hovered = app.input.gizmo_hover();
        app.mouse_button(MouseButton::Left, true);
        for k in 1..=8 {
            app.cursor_moved(grab + (to - grab) * (k as f32 / 8.0));
            app.render(Some(&buffer))?;
        }
        app.mouse_button(MouseButton::Left, false);
        app.render(Some(&buffer))?;
        // Back over the handle, as the pointer would rest: it lights up.
        app.cursor_moved(to);
        dragged = format!("handle {hovered:?} dragged {:.0} px", (to - grab).length());
    }
    settle(&mut app, &buffer, 8)?;
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    eprintln!(
        "viewer scene: {} ({}x{}); {} entities, {} selected ({mode:?}); {dragged}; before: {before}; after: {}",
        png.display(),
        size[0],
        size[1],
        entities.len(),
        chosen.id,
        values(&app)
    );
    Ok(())
}

/// `snapshot`, or with `paused`, the timeline paused on its first 2D scene of
/// that page (`home --snapshot … --page viewer-diagram` or `viewer-sources`).
pub fn snapshot_page(
    options: ViewerOptions,
    demo: Option<&str>,
    paused: Option<PausedPage>,
    png: &std::path::Path,
) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    let (demo, values) = match demo {
        Some(spec) => split_values(spec)?,
        None => (None, Vec::new()),
    };
    let playing = options.timeline.is_some() && paused.is_none();
    let (mut app, gpu, size) = offscreen_app(options, demo)?;
    if playing {
        app.play_from_snapshot();
        // The clock holds the frame: it starts counting an hour from now.
        app.timeline_anchor = (
            Instant::now() + std::time::Duration::from_secs(3600),
            app.model.timeline_frame(),
        );
    } else if let Some(page) = paused {
        let wanted = |b: &crate::shot::TimelineBeat| {
            b.kind == SceneType::TwoD && b.shows_diagram() == (page == PausedPage::Diagram)
        };
        let beat = app
            .timeline
            .as_ref()
            .and_then(|t| t.beats.iter().find(|b| wanted(b)))
            .ok_or_else(|| anyhow::anyhow!("the timeline has no {page:?} 2D scene"))?;
        let cursor = Change::SetTimelineCursor {
            frame: beat.start_frame + beat.frames / 2,
            mode: true,
            playing: false,
        };
        let _ = app.send(Msg::new(Source::Script, cursor));
        app.render(None)?;
        if page == PausedPage::Diagram {
            let preset = Change::SetDiagramPreset(Some((2.5, [0.35, 0.5])));
            let _ = app.send(Msg::new(Source::Script, preset));
        }
    } else {
        let defaults = app.default_state(app.model.shot().demo);
        let _ = app.send(Msg::new(
            Source::Script,
            Change::ReplaceShot(Box::new(defaults)),
        ));
    }
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    // egui sizes its areas on the first passes, and fades them in over its
    // clock; a still view's history (FrameRequest::history) fills over 16 frames.
    settle(&mut app, &buffer, SETTLE_FRAMES)?;
    if !values.is_empty() {
        // The page's values go in as the dock would set them once the viewer has settled, and settle again, so
        // the page is the same still the RPC session draws after `values.set` and `step`.
        let map: serde_json::Map<String, serde_json::Value> = values.iter().cloned().collect();
        let resolved = super::session::resolve_values(&map).map_err(|e| anyhow::anyhow!("{e}"))?;
        // A playing timeline refuses them, as it refuses `values.set`: the page fails with that error.
        let set = Msg::new(Source::Script, Change::SetValues(resolved));
        if let Err(Refusal::Playing { what }) = app.send(set) {
            anyhow::bail!("{}", super::session::SessionError::Playing { what });
        }
        settle(&mut app, &buffer, SETTLE_FRAMES)?;
    }
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    eprintln!(
        "viewer: {} ({}x{}, {})",
        png.display(),
        size[0],
        size[1],
        match (playing, paused) {
            (true, _) => "the timeline playing",
            (_, Some(PausedPage::Diagram)) => "paused on a diagram",
            (_, Some(PausedPage::Sources)) => "paused on a sources card",
            _ => "the first demonstration",
        }
    );
    Ok(())
}

impl App {
    /// Do `action` as a snapshot page's script; what it refuses is dropped, as the dock drops it.
    fn script(&mut self, action: Change) {
        let _ = self.send(Msg::new(Source::Script, action));
    }

    /// A snapshot's timeline set playing where it is, its clock untouched.
    fn play_from_snapshot(&mut self) {
        let cursor = Change::SetTimelineCursor {
            frame: self.model.timeline_frame(),
            mode: self.model.timeline_mode(),
            playing: true,
        };
        let _ = self.send(Msg::new(Source::Script, cursor));
    }
}

/// The viewer offscreen playing its timeline from `options.start_frame`: held there while egui and the view's
/// history settle, then played `frames` frames, one per render, as a playing viewer moves on; the last one as
/// a PNG (`home --snapshot … --page viewer-timeline@<frame>[+<frames>]`).
pub fn snapshot_played(options: ViewerOptions, frames: u64, png: &std::path::Path) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    anyhow::ensure!(options.timeline.is_some(), "no timeline to play");
    let (mut app, gpu, size) = offscreen_app(options, None)?;
    app.play_from_snapshot();
    // The clock holds the frame while the view settles: it starts counting an hour from now.
    app.timeline_anchor = (
        Instant::now() + std::time::Duration::from_secs(3600),
        app.model.timeline_frame(),
    );
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 16)?;
    let from = app.model.timeline_frame();
    app.frame_by_frame = true;
    for _ in 0..frames {
        app.render(Some(&buffer))?;
    }
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    let beat = app
        .timeline
        .as_ref()
        .map(|t| t.beat_at(app.model.timeline_frame()).1.id.clone())
        .unwrap_or_default();
    eprintln!(
        "viewer: {} ({}x{}, the timeline played from frame {from} to {} in {beat})",
        png.display(),
        size[0],
        size[1],
        app.model.timeline_frame(),
    );
    Ok(())
}

/// The left button pressed (or let go) at `at`, as egui sees it.
fn press(app: &mut App, at: egui::Pos2, pressed: bool) {
    app.input.push_egui(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    })
}

/// A drag from `from` to `to` in steps, a frame each (read back into `buffer`), as egui sees a pointer.
fn drag(app: &mut App, buffer: &wgpu::Buffer, from: egui::Pos2, to: egui::Pos2) -> Result<()> {
    app.input.push_egui(egui::Event::PointerMoved(from));
    app.render(Some(buffer))?;
    press(app, from, true);
    app.render(Some(buffer))?;
    for k in 1..=6 {
        app.input.push_egui(egui::Event::PointerMoved(
            from + (to - from) * (k as f32 / 6.0),
        ));
        app.render(Some(buffer))?;
    }
    press(app, to, false);
    app.render(Some(buffer))?;
    // The drop's actions apply after the frame that saw it: one more, to lay it out.
    app.render(Some(buffer))?;
    Ok(())
}

/// The windows of a layout: each one's dock, size, and place.
fn describe_windows(l: &crate::ui::Layout) -> String {
    use crate::ui::windows::WindowId;
    WindowId::ALL
        .iter()
        .filter_map(|id| l.window(*id))
        .map(|w| {
            format!(
                "{} {:?} {:.0}×{:.0} at ({:.0}, {:.0})",
                w.id.key(),
                w.dock,
                w.frame.width(),
                w.frame.height(),
                w.frame.min.x,
                w.frame.min.y
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A check of the camera's modes: kept when it holds, else the run fails naming it.
fn camera_check(checks: &mut Vec<String>, ok: bool, what: String) -> Result<()> {
    anyhow::ensure!(ok, "viewer camera: {what}");
    checks.push(what);
    Ok(())
}

/// A drag of `button` by `by` window pixels from `center`, a frame a step (read back into `buffer`).
fn camera_drag(
    app: &mut App,
    (buffer, center): (&wgpu::Buffer, Vec2),
    button: MouseButton,
    by: Vec2,
) -> Result<()> {
    app.cursor_moved(center);
    app.render(Some(buffer))?;
    app.mouse_button(button, true);
    for k in 1..=5 {
        app.cursor_moved(center + by * (k as f32 / 5.0));
        app.render(Some(buffer))?;
    }
    app.mouse_button(button, false);
    app.render(Some(buffer))?;
    Ok(())
}

/// A key held for a few frames, through the keyboard's handler too (a fly key is not a shortcut): the camera
/// it leaves.
fn hold_key(
    app: &mut App,
    buffer: &wgpu::Buffer,
    code: KeyCode,
) -> Result<crate::camera::OrbitCamera> {
    app.input.key_state(code, true);
    app.key(code, None);
    for _ in 0..6 {
        std::thread::sleep(std::time::Duration::from_millis(15));
        app.render(Some(buffer))?;
    }
    app.input.key_state(code, false);
    app.render(Some(buffer))?;
    Ok(app.model.shot().camera)
}

/// The viewer offscreen with its help card open (`home --snapshot … --page viewer-help[:<context>]`): in the
/// view (`viewport`, the default), with the first object that moves selected (`entity`), or with the frame
/// graph's DAG in the panel (`graph`); the card lists what each context it is in accepts.
pub fn snapshot_help(
    options: ViewerOptions,
    context: Option<&str>,
    png: &std::path::Path,
) -> Result<()> {
    use crate::readback::{read_rgba, readback_buffer, write_png};
    let (mut app, gpu, size) = offscreen_app(
        ViewerOptions {
            settings: None,
            ..options
        },
        None,
    )?;
    let defaults = app.default_state(app.model.shot().demo);
    let _ = app.send(Msg::new(
        Source::Script,
        Change::ReplaceShot(Box::new(defaults)),
    ));
    let buffer = readback_buffer(&gpu.device, size[0], size[1]);
    settle(&mut app, &buffer, 2)?;
    let context = context.unwrap_or("viewport");
    match context {
        "viewport" => {}
        "entity" => {
            let entities = crate::entity::list(app.model.shot(), &app.renderer().statics);
            let chosen = pick_entity(&entities, None)?;
            app.script(Change::Select(Some(chosen.id.clone())));
        }
        "graph" => app.script(Change::SetPanel(crate::shot::PanelMode::Dag)),
        other => anyhow::bail!("viewer-help:{other}: the contexts are viewport, entity, graph"),
    }
    app.script(Change::ToggleHelp);
    settle(&mut app, &buffer, 4)?;
    write_png(
        png,
        size[0],
        size[1],
        &read_rgba(&gpu.device, &gpu.queue, &buffer, size),
    )?;
    eprintln!(
        "viewer help: {} ({}x{}); the card open in the {context} context",
        png.display(),
        size[0],
        size[1]
    );
    Ok(())
}

/// The entity `entity` names (its `Entity::id`), or the first that moves and shows.
fn pick_entity(
    entities: &[crate::entity::Entity],
    entity: Option<&str>,
) -> Result<crate::entity::Entity> {
    Ok(match entity {
        Some(id) => entities.iter().find(|e| e.id == id).ok_or_else(|| {
            anyhow::anyhow!(
                "no entity `{id}` (the scene's: {})",
                entities
                    .iter()
                    .map(|e| e.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?,
        None => entities
            .iter()
            .find(|e| e.movable() && e.visible)
            .ok_or_else(|| anyhow::anyhow!("nothing in the scene moves"))?,
    }
    .clone())
}
