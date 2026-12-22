//! The viewer's RGBA target read back instead of presented to a surface.
use crate::readback;
use crate::viewer::*;
use query::Image;

pub(in crate::viewer) struct Offscreen {
    pub buffer: wgpu::Buffer,
    pub size: [u32; 2],
}

impl Offscreen {
    pub fn new(gpu: &Gpu, size: [u32; 2]) -> Self {
        Self {
            buffer: readback::readback_buffer(&gpu.device, size[0], size[1]),
            size,
        }
    }

    pub fn draw(&self, app: &mut App) -> Result<()> {
        app.redraw(Some(&self.buffer))
    }

    pub fn read(&self, app: &App) -> Image {
        let gpu = &app.renderer().gpu;
        Image {
            rgba: readback::read_rgba(&gpu.device, &gpu.queue, &self.buffer, self.size),
            size: self.size,
            rect: None,
            frame: self.size,
        }
    }

    /// The viewer without a window, on `demo` (its key) or the first demonstration, on `gpu` (the RPC session
    /// keeps one device; a snapshot makes its own): its scene loaded, the clocks ready. The caller settles it.
    pub(in crate::viewer) fn load(
        gpu: Gpu,
        options: ViewerOptions,
        demo: Option<&str>,
    ) -> Result<(App, [u32; 2])> {
        let size = [options.width.max(64), options.height.max(64)];
        let mut app = App::new(ViewerOptions {
            audio: None,
            ..options
        })?;
        app.apply_scripted(Change::CancelIntro);
        app.clock.set_fixed_dt(Some(1.0 / 60.0));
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
        app.clock.reset_tick(std::time::Instant::now());
        Ok((app, size))
    }
}
