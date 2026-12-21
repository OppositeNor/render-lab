//! What a change asks of the world beyond the model (src/viewer/model/update.rs returns it; the viewer runs it):
//! the narration's player, the clock's notices, the settings file, and leaving, which `update` itself never touches.

/// A piece of I/O a change asks for, run in order once `update` returns, before the features' follow-ups.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Effect {
    /// Start the narration at timeline frame `frame`, at `speed`, and anchor the timeline's clock there (later by
    /// the player's start-up delay, when it starts).
    RestartAudio { frame: u64, speed: f32 },
    /// Silence the narration.
    StopAudio,
    /// The narration's gain from now on (src/volume.rs `Volume::gain`).
    SetGain(f32),
    /// The timeline was skipped this many seconds: the viewport says so, presses in a row adding up.
    Skipped(i64),
    /// Write the layout to the settings file, the other settings as it has them (a popup says so if it fails).
    SaveLayout(crate::config::ViewerLayout),
    /// Leave the viewer after this frame, as `ViewerExit` says.
    Exit(crate::viewer::ViewerExit),
}
