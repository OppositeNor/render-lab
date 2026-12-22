//! The window's view: its surface, what the last frame drew there (for the pointer and the RPC reads), and
//! presenting a rendered frame on it.

use crate::frame::FrameContent;
use crate::renderer::Renderer;
use crate::shot::Timeline;
use crate::viewer::{Pending, Surface};
use std::path::{Path, PathBuf};
use winit::dpi::PhysicalSize;

/// What the window holds between frames; the model holds none of it.
pub(crate) struct WindowView {
    pub(in crate::viewer) surface: Option<Surface>,
    /// The window while its scene loads.
    pub(in crate::viewer) pending: Option<Pending>,
    pub(in crate::viewer) ui_has_pointer: bool,
    /// The dock's slider rectangles from the last frame.
    pub(in crate::viewer) dock_widgets: Vec<(String, egui::Rect)>,
    pub(in crate::viewer) last_content: Option<FrameContent>,
    /// The main view's last content when it was not the one on screen (the free camera on).
    pub(in crate::viewer) last_main_content: Option<FrameContent>,
    /// The insets of the last frame drawn, for clicks (`UiReport::insets`).
    pub(in crate::viewer) last_insets: Vec<crate::ui::InsetArea>,
    /// Every beat of the timeline, for the bar's hover preview.
    pub(in crate::viewer) bar_sections: Vec<crate::ui::BarSection>,
    /// The bar's hover preview drawn last frame (for the autotest).
    pub(in crate::viewer) bar_hover: Option<String>,
    /// The window's cursor as last set (egui's request, src/renderer/ `cursor`).
    pub(in crate::viewer) cursor_icon: egui::CursorIcon,
    /// F11: save the next presented frame (`readback::screenshot`).
    pub(in crate::viewer) screenshot: bool,
    pub(in crate::viewer) frames: u64,
    /// The frames shown: presented to the window (or, without one, drawn as it would be). The inspector's
    /// renders count in `frames`, not here.
    pub(in crate::viewer) presented: u64,
}

/// What presenting a rendered frame did.
pub(crate) enum Presented {
    /// Shown (or, headless, counted as shown), with where the screenshot it was asked for went.
    Shown(Option<anyhow::Result<PathBuf>>),
    /// The swapchain is out of date: the window is configured again at this size, and nothing shown.
    Outdated(PhysicalSize<u32>),
    /// The swapchain gave no frame: nothing shown.
    Skipped,
}

impl WindowView {
    pub(crate) fn new(timeline: Option<&Timeline>) -> WindowView {
        WindowView {
            surface: None,
            pending: None,
            ui_has_pointer: false,
            dock_widgets: Vec::new(),
            last_content: None,
            last_main_content: None,
            last_insets: Vec::new(),
            bar_sections: timeline
                .map(crate::viewer::view::frame::bar_sections)
                .unwrap_or_default(),
            bar_hover: None,
            cursor_icon: egui::CursorIcon::Default,
            screenshot: false,
            frames: 0,
            presented: 0,
        }
    }

    /// Presents the renderer's frame: blits the RGBA frame to the swapchain, saving it first when a screenshot
    /// was asked for; headless (no window), the rendered frame is the one shown.
    pub(crate) fn present(&mut self, renderer: &Renderer, screenshot_root: &Path) -> Presented {
        let Some(surface) = self.surface.as_ref() else {
            self.frames += 1;
            self.presented += 1;
            return Presented::Shown(None);
        };
        let frame = match surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                return Presented::Outdated(surface.window.inner_size());
            }
            _ => return Presented::Skipped,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = renderer
            .gpu
            .device
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&surface.blit);
            pass.set_bind_group(0, renderer.frame_bind_group_ref(), &[]);
            pass.set_bind_group(1, &surface.blit_group, &[]);
            pass.draw(0..3, 0..1);
        }
        renderer.gpu.queue.submit([encoder.finish()]);
        let saved = std::mem::take(&mut self.screenshot).then(|| {
            crate::readback::screenshot(
                &renderer.gpu.device,
                &renderer.gpu.queue,
                &frame.texture,
                screenshot_root,
            )
        });
        surface.window.pre_present_notify();
        renderer.gpu.queue.present(frame);
        self.frames += 1;
        self.presented += 1;
        Presented::Shown(saved)
    }
}
