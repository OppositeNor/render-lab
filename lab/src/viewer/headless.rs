//! The viewer without a window (`home --window headless`, src/home/headless.rs): its scene loaded on the lab's
//! GPU device and its frames drawn offscreen about sixty times a second, each with remote control's calls run
//! before it, as the windowed viewer's redraws are, until it leaves. Nothing is shown and no input comes but the
//! agents'.

use super::*;

/// How often the viewer draws, as a window at sixty frames a second would.
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// Runs the viewer of `options` headless on `gpu` until it leaves: how it was left, and the narration's volume and
/// the layout it was left with, as `run_on` returns them.
pub fn run_headless(
    gpu: &Gpu,
    options: ViewerOptions,
) -> Result<(ViewerExit, Volume, crate::config::ViewerLayout)> {
    let size = [options.width.max(64), options.height.max(64)];
    // Headless, nothing is heard either.
    let mut app = App::new(ViewerOptions {
        audio: None,
        ..options
    })?;
    let scene = investigation::current().demo_scene(app.model.shot().demo);
    let mut loading = Loading::start(investigation::current(), gpu.clone(), scene, size);
    // The agents' calls run while the scene loads; an `open` of another investigation leaves before it is ready.
    let mut renderer = loop {
        if let Some(renderer) = loading.poll() {
            break renderer?;
        }
        app.poll_loading();
        if app.leaving {
            return Ok((app.exit, app.model.narration(), app.model.layout()));
        }
        std::thread::sleep(FRAME);
    };
    renderer.ui_scale = app.options.ui_scale;
    app.renderer = Some(renderer);
    // The scene is loaded: the clocks start now, as the windowed viewer's do.
    let now = Instant::now();
    app.last_tick = now;
    app.timeline_anchor = (now, app.model.timeline_frame());
    if let Some((_, started)) = app.intro.as_mut() {
        *started = now;
    }
    while !app.leaving {
        let started = Instant::now();
        app.redraw_served()?;
        std::thread::sleep(FRAME.saturating_sub(started.elapsed()));
    }
    app.stop_audio();
    Ok((app.exit, app.model.narration(), app.model.layout()))
}
