//! The desktop lab without a window (`home --window headless`): no homepage is drawn and nothing is shown, but
//! remote control runs as on the desktop, and an agent's `open` runs the viewer offscreen
//! (`viewer::run_headless`) on a GPU device of the lab's own. It needs no display, so the CI checks the live host
//! with it (`tools/rpc_check.py --attach --headless`). It runs until the process is ended.

use super::*;

/// How often the homepage's loop polls the agents' calls, as a window's redraws would.
const FRAME: std::time::Duration = std::time::Duration::from_millis(16);

/// The homepage's loop, headless: agents' calls polled about sixty times a second, and each demonstration an
/// agent opens run in the offscreen viewer until it leaves.
pub(super) fn run(options: &HomeOptions) -> Result<()> {
    let gpu =
        Gpu::new(gpu::instance(None), None).context("opening a GPU device without a window")?;
    eprintln!("GPU: {} · headless", gpu.info.name);
    let mut home = Home::new(options.manifest_dir.clone(), options.config_path.clone());
    let size = PhysicalSize::new(options.width, options.height);
    let _remote = RemoteOff;
    loop {
        // An agent's `open` goes to its viewer, which runs until it leaves (for the homepage or another one).
        if let Some(navigate) = crate::remote::live::take_navigation() {
            let choice = Choice::Explore {
                investigation: navigate.investigation,
            };
            let Some(mut viewer_options) = viewer_options(choice, &home, options, size) else {
                return Ok(());
            };
            viewer_options.demo = Some(navigate.demo);
            let exit = viewer::run_headless(&gpu, viewer_options);
            let failed = exit.as_ref().err().map(|e| format!("{e:#}"));
            crate::remote::live::left_viewer(failed.as_deref());
            if let Some(why) = failed.as_deref() {
                log::warn!("the headless viewer failed: {why}");
            }
            if !finish(exit, &mut home) {
                return Ok(());
            }
            continue;
        }
        crate::remote::live::set_enabled(options.remote.unwrap_or(home.applied.remote));
        crate::remote::live::poll_home();
        std::thread::sleep(FRAME);
    }
}
