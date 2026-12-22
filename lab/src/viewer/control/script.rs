//! Scripted changes use the viewer's update. Pointer and key sequences exercise the input handlers themselves.
use crate::viewer::*;

/// A window event delivered to an investigation's scripted test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Resized { width: u32, height: u32 },
}

pub(in crate::viewer) fn send(app: &mut Viewer, change: Change) -> Result<msg::Outcome, Refusal> {
    app.send(Msg::new(Source::Script, change))
}

/// A test may wait several redraws without sending any changes.
pub(in crate::viewer) fn tick(app: &mut Viewer) -> bool {
    let Some(test) = app.autotest.as_mut() else {
        return false;
    };
    let changes = test.tick(&app.model);
    for change in changes {
        app.apply_scripted(change);
    }
    app.autotest.as_ref().is_some_and(|test| test.done())
}

pub(in crate::viewer) fn set_fixed_dt(app: &mut Viewer, dt: f32) {
    app.clock.set_fixed_dt(Some(dt));
}

pub(in crate::viewer) fn wait_loaded(app: &mut Viewer, gpu: Gpu, size: [u32; 2]) -> Result<()> {
    let scene = investigation::current().demo_scene(app.model().shot().demo);
    let mut renderer = Loading::start(investigation::current(), gpu, scene, size).wait()?;
    renderer.ui_scale = app.options.ui_scale;
    app.renderer = Some(renderer);
    // The scene is ready. Start the clock here to exclude the load time.
    app.clock.reset_tick(Instant::now());
    Ok(())
}

pub(in crate::viewer) fn defaults(app: &mut Viewer) {
    let defaults = app.default_state(app.model().shot().demo);
    app.apply_scripted(Change::ReplaceShot(Box::new(defaults)));
}

/// Show playback at the starting frame while the interface and history settle.
pub(in crate::viewer) fn hold_playback(app: &mut Viewer) {
    app.apply_scripted(Change::SetTimelineCursor {
        frame: app.model().timeline_frame(),
        mode: app.model().timeline_mode(),
        playing: true,
    });
    let frame = app.model().timeline_frame();
    app.clock.hold(frame);
}

/// How many frames an offscreen viewer settles before a still is read (the RPC session opens the same way).
pub(in crate::viewer) const SETTLE_FRAMES: usize = 16;

/// `frames` frames of an offscreen viewer drawn into `buffer`, each half a
/// second after the one before (at 60 fps), so what eases in has settled.
pub(in crate::viewer) fn wait_frames(
    app: &mut Viewer,
    buffer: &wgpu::Buffer,
    frames: usize,
) -> Result<()> {
    for _ in 0..frames {
        app.render(Some(buffer))?;
        app.window.frames += 30;
    }
    Ok(())
}

fn press(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

/// Each event takes a frame. Leaving gives the page a pass to lay out its new controls.
pub(crate) fn click_at(at: egui::Pos2) -> [egui::Event; 4] {
    [
        egui::Event::PointerMoved(at),
        press(at, true),
        press(at, false),
        egui::Event::PointerGone,
    ]
}

pub(crate) fn click(widgets: &[(String, egui::Rect)], name: &str) -> Option<[egui::Event; 4]> {
    let (_, rect) = widgets.iter().find(|(key, _)| key == name)?;
    Some(click_at(rect.center()))
}

/// A drag from `from` to `to` in steps, a frame each (read back into `buffer`), as egui sees a pointer.
pub(in crate::viewer) fn drag(
    app: &mut Viewer,
    buffer: &wgpu::Buffer,
    from: egui::Pos2,
    to: egui::Pos2,
) -> Result<()> {
    app.input.push_egui(egui::Event::PointerMoved(from));
    app.render(Some(buffer))?;
    app.input.push_egui(press(from, true));
    app.render(Some(buffer))?;
    for k in 1..=6 {
        app.input.push_egui(egui::Event::PointerMoved(
            from + (to - from) * (k as f32 / 6.0),
        ));
        app.render(Some(buffer))?;
    }
    app.input.push_egui(press(to, false));
    app.render(Some(buffer))?;
    // The drop's actions apply after the frame that saw it: one more, to lay it out.
    app.render(Some(buffer))?;
    Ok(())
}

/// The windows of a layout: each one's dock, size, and place.
/// Drag in viewport pixels and report the handle under the pointer before the press.
pub(in crate::viewer) fn viewport_drag(
    app: &mut Viewer,
    buffer: &wgpu::Buffer,
    from: Vec2,
    by: Vec2,
    steps: u32,
) -> Result<Option<crate::gizmo::Handle>> {
    app.cursor_moved(from);
    app.render(Some(buffer))?;
    let hovered = app.input.gizmo_hover();
    app.mouse_button(MouseButton::Left, true);
    for k in 1..=steps {
        app.cursor_moved(from + by * (k as f32 / steps as f32));
        app.render(Some(buffer))?;
    }
    app.mouse_button(MouseButton::Left, false);
    app.render(Some(buffer))?;
    Ok(hovered)
}

/// A key held for a few frames, through the keyboard's handler too (a fly key is not a shortcut): the camera
/// it leaves.
pub(in crate::viewer) fn key(
    app: &mut Viewer,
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
    Ok(app.model().shot().camera)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_targets_the_control_and_releases_before_leaving() {
        let at = egui::pos2(30.0, 60.0);
        let widgets = [(
            "play".to_owned(),
            egui::Rect::from_center_size(at, egui::vec2(10.0, 20.0)),
        )];
        assert!(click(&widgets, "missing").is_none());
        let [hover, down, up, leave] = click(&widgets, "play").unwrap();
        assert!(matches!(hover, egui::Event::PointerMoved(pos) if pos == at));
        assert!(
            matches!(down, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, .. } if pos == at)
        );
        assert!(
            matches!(up, egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, .. } if pos == at)
        );
        assert!(matches!(leave, egui::Event::PointerGone));
    }

    #[derive(Default)]
    struct Test {
        resized: bool,
        done: bool,
    }

    impl ViewerTest for Test {
        fn on_event(&mut self, event: &Event) {
            self.resized = matches!(
                event,
                Event::Resized {
                    width: 800,
                    height: 600
                }
            );
        }

        fn tick(&mut self, model: &Model) -> Vec<Change> {
            if !self.resized {
                return Vec::new();
            }
            let mut camera = model.shot().camera;
            camera.yaw += 5.0;
            self.done = true;
            vec![
                Change::PlaceMainCamera(camera),
                Change::PlaceFreeCamera(Default::default()),
            ]
        }

        fn done(&self) -> bool {
            self.done
        }

        fn finish(&self) -> Result<bool> {
            Ok(self.done)
        }

        fn report(&self) -> &std::path::Path {
            std::path::Path::new("test.json")
        }
    }

    #[test]
    fn waiting_is_distinct_from_finishing_and_the_last_changes_are_scripted() {
        investigation::scoped(crate::values::tests::test_investigation(), || {
            let mut app = Viewer::for_clock_test();
            app.autotest = Some(Box::<Test>::default());
            assert!(!tick(&mut app));
            assert_eq!(app.take_moved(), Moved::default());
            app.autotest.as_mut().unwrap().on_event(&Event::Resized {
                width: 800,
                height: 600,
            });
            assert!(tick(&mut app));
            let moved = app.take_moved();
            assert_eq!(moved.main, [Source::Script]);
            assert_eq!(moved.free, [Source::Script]);
        });
    }
}
