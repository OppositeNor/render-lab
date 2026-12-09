//! The external media tools the lab starts: FFplay, which plays a track
//! (src/audio.rs), and FFmpeg, which encodes a recorded timeline (src/record.rs).
//! Both come with the video build's Conda environment (tools/video/setup.sh),
//! whose prefix `RENDER_LAB_VIDEO_ENV` names and which otherwise lives at
//! `.cache/video-env` under the repository root; each is overridden by its own
//! variable (`FFPLAY`, `FFMPEG`) and falls back to the name PATH resolves.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// FFplay: `FFPLAY`, the video environment's own, or PATH.
pub fn ffplay(manifest_dir: &Path) -> PathBuf {
    locate(std::env::var_os("FFPLAY"), &prefix(manifest_dir), "ffplay")
}

/// FFmpeg: `FFMPEG`, the video environment's own, or PATH.
pub fn ffmpeg(manifest_dir: &Path) -> PathBuf {
    locate(std::env::var_os("FFMPEG"), &prefix(manifest_dir), "ffmpeg")
}

/// The video environment's prefix: `RENDER_LAB_VIDEO_ENV`, or
/// `.cache/video-env` under the repository root.
fn prefix(manifest_dir: &Path) -> PathBuf {
    match std::env::var_os("RENDER_LAB_VIDEO_ENV") {
        Some(path) => PathBuf::from(path),
        None => manifest_dir.join(".cache/video-env"),
    }
}

/// `program` among the environment's binaries: Windows keeps them in
/// `Library/bin` under their `.exe` names, the other platforms in `bin`.
fn in_environment(program: &str) -> PathBuf {
    if cfg!(windows) {
        Path::new("Library/bin").join(format!("{program}.exe"))
    } else {
        Path::new("bin").join(program)
    }
}

/// The program to start: `explicit` when set, else the environment's own, else
/// `program`, which PATH resolves.
fn locate(explicit: Option<OsString>, environment: &Path, program: &str) -> PathBuf {
    if let Some(path) = explicit {
        return PathBuf::from(path);
    }
    let local = environment.join(in_environment(program));
    if local.is_file() {
        local
    } else {
        PathBuf::from(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty video environment with both platforms' binary folders.
    fn environment(test: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("render-lab-media-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("Library/bin")).unwrap();
        dir
    }

    #[test]
    fn the_environment_comes_before_path() {
        let dir = environment("own");
        let binary = dir.join(in_environment("ffplay"));
        std::fs::write(&binary, b"").unwrap();
        assert_eq!(locate(None, &dir, "ffplay"), binary);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_explicit_program_comes_first() {
        let dir = environment("explicit");
        std::fs::write(dir.join(in_environment("ffplay")), b"").unwrap();
        let explicit = PathBuf::from("C:\\tools\\ffplay.exe");
        assert_eq!(
            locate(Some(explicit.clone().into()), &dir, "ffplay"),
            explicit
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_environment_falls_back_to_path() {
        let dir = environment("missing");
        assert_eq!(locate(None, &dir, "ffplay"), PathBuf::from("ffplay"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_environment_keeps_its_binaries_where_its_platform_does() {
        let expected = if cfg!(windows) {
            Path::new("Library/bin/ffmpeg.exe")
        } else {
            Path::new("bin/ffmpeg")
        };
        assert_eq!(in_environment("ffmpeg"), expected);
    }
}
