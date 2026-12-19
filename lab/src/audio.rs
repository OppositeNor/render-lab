//! Sound through an `ffplay` process: the viewer's narration track,
//! started at the timeline's position and stopped when the viewer pauses,
//! seeks, or quits, and the homepage's music, looping while it is shown.
//! Each plays at a gain (the user's `Volume`, src/volume.rs); FFplay takes
//! it when it starts, so a player restarts to take a new one.
//! The lab has no audio stack of its own; FFplay ships with the video
//! build's Conda environment (or `FFPLAY` / PATH).

mod process;

use process::Player;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub struct AudioPlayer {
    ffplay: PathBuf,
    track: PathBuf,
    /// Loop the track for ever, fading in over these seconds.
    looping: Option<f32>,
    /// The factor the sound is scaled by (0 to 1); at 0 nothing is started.
    gain: f32,
    /// How fast it plays (1 the track's own speed), its pitch kept (FFmpeg's `atempo`).
    speed: f32,
    /// The playing process tree, ended when this player is dropped or restarted.
    player: Option<Player>,
    /// A test records the start position and gain instead of spawning FFplay.
    #[cfg(test)]
    pub(crate) starts: Option<Vec<(f64, f32)>>,
}

impl AudioPlayer {
    /// A player for `track`, or None when the file is missing.
    pub fn new(track: PathBuf, manifest_dir: &Path) -> Option<AudioPlayer> {
        if !track.is_file() {
            return None;
        }
        let ffplay = crate::media::ffplay(manifest_dir);
        Some(AudioPlayer {
            ffplay,
            track,
            looping: None,
            gain: 1.0,
            speed: 1.0,
            player: None,
            #[cfg(test)]
            starts: None,
        })
    }

    #[cfg(test)]
    pub(crate) fn recording() -> Self {
        Self {
            track: PathBuf::new(),
            ffplay: PathBuf::new(),
            looping: None,
            gain: 1.0,
            speed: 1.0,
            player: None,
            starts: Some(Vec::new()),
        }
    }

    /// Loop the track for ever, fading in over `fade` seconds.
    pub fn looping(mut self, fade: f32) -> AudioPlayer {
        self.looping = Some(fade);
        self
    }

    /// The gain of the next `play_from`; playing on takes it only when restarted.
    pub fn set_gain(&mut self, gain: f32) {
        self.gain = gain.clamp(0.0, 1.0);
    }

    /// The speed of the next `play_from` (0.25 to 4), its pitch kept.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = speed.clamp(0.25, 4.0);
    }

    pub fn track(&self) -> &Path {
        &self.track
    }

    /// Play from `seconds` (restarting if already playing). Returns false if
    /// FFplay could not be started, or nothing would be heard (a gain of 0).
    pub fn play_from(&mut self, seconds: f64) -> bool {
        self.stop();
        if self.gain <= 0.0 {
            return false;
        }
        #[cfg(test)]
        if let Some(starts) = &mut self.starts {
            starts.push((seconds, self.gain));
            return true;
        }
        let mut filter = format!("volume={:.2}", self.gain);
        filter.push_str(&atempo(self.speed));
        let mut args: Vec<OsString> = vec![
            "-nodisp".into(),
            "-autoexit".into(),
            "-loglevel".into(),
            "quiet".into(),
            "-ss".into(),
            format!("{:.3}", seconds.max(0.0)).into(),
        ];
        if let Some(fade) = self.looping {
            args.extend(["-loop".into(), "0".into()]);
            filter.push_str(&format!(",afade=t=in:d={fade:.1}"));
        }
        args.extend(["-af".into(), filter.into()]);
        args.push(self.track.as_os_str().to_owned());
        match Player::spawn(&self.ffplay, &args) {
            Ok(player) => {
                self.player = Some(player);
                true
            }
            Err(_) => false,
        }
    }

    pub fn stop(&mut self) {
        // Dropping the player ends it and everything it started.
        self.player = None;
    }
}

/// FFmpeg's `atempo` filters for `speed`, each between 0.5 and 2 (older
/// FFmpegs take no more), so 0.25 is two of 0.5 and 4 two of 2; none at 1.
pub fn atempo(speed: f32) -> String {
    let mut out = String::new();
    let mut rest = speed.clamp(0.25, 4.0) as f64;
    while rest < 0.5 - 1e-6 || rest > 2.0 + 1e-6 {
        let step = if rest < 1.0 {
            0.5
        } else {
            2.0
        };
        out.push_str(&format!(",atempo={step}"));
        rest /= step;
    }
    if (rest - 1.0).abs() > 1e-6 {
        out.push_str(&format!(",atempo={rest:.4}"));
    }
    out
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn atempo_keeps_each_filter_between_half_and_double() {
        assert_eq!(super::atempo(1.0), "");
        assert_eq!(super::atempo(1.5), ",atempo=1.5000");
        assert_eq!(super::atempo(0.25), ",atempo=0.5,atempo=0.5000");
        assert_eq!(super::atempo(4.0), ",atempo=2,atempo=2.0000");
        assert_eq!(super::atempo(0.75), ",atempo=0.7500");
    }
}
