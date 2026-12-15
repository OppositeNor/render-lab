//! What an investigation's selftest (`Investigation::selftest`) is built
//! from: its report of checks, frames of single states, and test inputs.

use crate::renderer::{FrameRequest, Renderer};
use crate::shot::{PanelMode, SceneType, ShotState, Timeline};
use crate::ui::{Chrome, MIN_TEXT_PT, UiReport};
use glam::Vec3;
use serde_json::{Value, json};

/// The checks run so far, each printed as it is recorded (PASS or FAIL and its name).
#[derive(Default)]
pub struct Report {
    /// `{name, passed, detail}`, in the order they ran, for the JSON report.
    pub checks: Vec<Value>,
}

impl Report {
    pub fn new() -> Report {
        Report::default()
    }

    pub fn check(&mut self, name: &str, passed: bool, detail: Value) {
        eprintln!(
            "{} {name}",
            if passed {
                "PASS"
            } else {
                "FAIL"
            }
        );
        self.checks
            .push(json!({"name": name, "passed": passed, "detail": detail}));
    }

    /// Every check passed.
    pub fn passed(&self) -> bool {
        self.checks.iter().all(|c| c["passed"] == true)
    }

    /// Writes the JSON report (`{passed, checks}`) to `path`: whether every check passed.
    pub fn write(&self, path: &std::path::Path) -> anyhow::Result<bool> {
        let passed = self.passed();
        let report = json!({"passed": passed, "checks": self.checks});
        std::fs::write(path, serde_json::to_string_pretty(&report)?)?;
        Ok(passed)
    }
}

/// A one-beat timeline of `width` x `height`, to render single states.
pub fn still_timeline(width: u32, height: u32) -> Timeline {
    serde_json::from_value(json!({
        "fps": 30, "width": width, "height": height, "totalFrames": 1, "title": "selftest", "engineLabel": "",
        "chapters": [{"number": 1, "title": "Selftest", "startFrame": 0, "endFrame": 1}],
        "beats": [{"id": "still", "chapter": 1, "kind": "3d", "startFrame": 0, "frames": 1, "headline": "Selftest frame", "captions": []}],
        "keys": []
    }))
    .expect("the still timeline is valid")
}

/// A recorder's request for `state` as a scene beat of `timeline`, at its first frame.
pub fn request<'a>(state: &'a ShotState, timeline: &'a Timeline) -> FrameRequest<'a> {
    request_at(state, timeline, 0)
}

/// A recorder's request for `state` as a scene beat of `timeline`, at `frame`.
pub fn request_at<'a>(
    state: &'a ShotState,
    timeline: &'a Timeline,
    frame: u64,
) -> FrameRequest<'a> {
    FrameRequest {
        state,
        scene_type: SceneType::ThreeD,
        diagram: None,
        math: None,
        beat_sources: &[],
        notices: false,
        references: false,
        chapter_number: 1,
        fade: 0.0,
        time: 0.0,
        raw_input: egui::RawInput {
            time: Some(0.0),
            ..Default::default()
        },
        chrome: Chrome::Recording { timeline, frame },
        stamp: None,
        focus: None,
        history: false,
        wait: true,
    }
}

/// Whether a frame's text is large enough (`MIN_TEXT_PT`), its labels lie inside the view and apart, and its
/// listing, readout rows, and formula fit at full size.
pub fn frame_fits(r: &UiReport) -> bool {
    !(r.min_text_pt < MIN_TEXT_PT
        || r.label_overlaps > 0
        || r.labels_outside > 0
        || r.code_overflow > 0
        || r.readout_overflow > 0
        || r.formula_scale.is_some_and(|s| s < 1.0))
}

/// A scene beat that did not fit (`frame_fits`): its id, the frame drawn, and what the frame's UI reported.
pub struct BeatMisfit {
    pub beat: String,
    pub frame: u64,
    pub report: UiReport,
}

/// What `check_beats` found: how many scene beats it drew, and those that did not fit.
pub struct BeatCheck {
    pub beats: usize,
    pub misfits: Vec<BeatMisfit>,
}

/// Draws every 3D beat of `timeline` at its middle frame, as the recording draws it, and checks it with
/// `frame_fits`. With `blocks`, a beat that shows a listing is drawn again in the block style, and the lines cut
/// there count with the text view's.
pub fn check_beats(renderer: &mut Renderer, timeline: &Timeline, blocks: bool) -> BeatCheck {
    let mut found = BeatCheck {
        beats: 0,
        misfits: Vec::new(),
    };
    for beat in (timeline.beats.iter()).filter(|b| b.kind == SceneType::ThreeD) {
        let frame = beat.start_frame + beat.frames / 2;
        let state = timeline.state_at(frame);
        let beat_request = || FrameRequest {
            chapter_number: beat.chapter,
            ..request_at(&state, timeline, frame)
        };
        let mut r = renderer.render_frame(beat_request(), None).report;
        if blocks && state.panel == PanelMode::Code {
            // A listing fits in the block style too.
            r.code_overflow +=
                crate::pseudocode::with_style(crate::pseudocode::Style::Blocks, || {
                    renderer
                        .render_frame(beat_request(), None)
                        .report
                        .code_overflow
                });
        }
        found.beats += 1;
        if !frame_fits(&r) {
            found.misfits.push(BeatMisfit {
                beat: beat.id.clone(),
                frame,
                report: r,
            });
        }
    }
    found
}

/// Deterministic pseudo-random numbers (xorshift) for test inputs.
pub struct Rng(pub u64);

impl Rng {
    #[allow(clippy::should_implement_trait)] // an endless stream of floats, not an iterator
    pub fn next(&mut self) -> f32 {
        // Xorshift's three shifts, then the top 24 bits as a float in [0, 1).
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }

    /// A direction, uniform over the sphere.
    pub fn unit(&mut self) -> Vec3 {
        loop {
            // A point in the cube, kept only inside the unit ball (and off its centre), is uniform once normalised.
            let v = Vec3::new(
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            );
            if v.length_squared() > 0.01 && v.length_squared() <= 1.0 {
                return v.normalize();
            }
        }
    }

    /// A direction in the hemisphere around `n`.
    pub fn above(&mut self, n: Vec3) -> Vec3 {
        let v = self.unit();
        if v.dot(n) < 0.05 {
            // A direction below (or barely above) the horizon is pushed up along n, by a random amount.
            (v - n * (v.dot(n) - 0.05 - self.next())).normalize()
        } else {
            v
        }
    }
}
