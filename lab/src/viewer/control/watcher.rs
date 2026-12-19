//! The shader watcher: the desktop viewer's live reload. About twice a second it asks which of the checkout's WGSL
//! files changed; the viewer reloads the renderer's pipelines when any did. The model holds nothing of it, so it
//! sends no message.

/// How often the watcher looks, in frames.
const EVERY: u64 = 30;

/// Whether the viewer watches the checkout's shaders (the desktop's) or reloads them only when asked (an RPC
/// session's client).
pub(crate) struct ShaderWatcher {
    attached: bool,
}

impl ShaderWatcher {
    pub(crate) fn new() -> ShaderWatcher {
        ShaderWatcher { attached: true }
    }

    pub(crate) fn set_attached(&mut self, on: bool) {
        self.attached = on;
    }

    /// The file names of the WGSL sources changed since the last look, read again, on every 30th frame while
    /// attached; `None` when it does not look or nothing changed.
    pub(crate) fn poll(&self, frames: u64) -> Option<Vec<String>> {
        if !self.attached || !frames.is_multiple_of(EVERY) {
            return None;
        }
        let changed = crate::resources::reload_changed();
        (!changed.is_empty()).then(|| {
            changed
                .iter()
                .map(|id| {
                    crate::resources::get(id)
                        .source()
                        .rsplit('/')
                        .next()
                        .unwrap_or_default()
                        .to_string()
                })
                .collect()
        })
    }
}
