//! The narrated timeline (`selftest --timeline`): every 3D beat drawn at its middle frame, as the recording draws
//! it, and its text, labels, listings, formulas, and readouts checked for size and fit.

use anyhow::{Result, anyhow};
use lab::renderer::Renderer;
use lab::shot::{SceneType, Timeline};
use lab::ui::{Chrome, MIN_TEXT_PT};
use lab::utility::selftest::{Report, request};
use serde_json::json;

pub fn check(report: &mut Report, path: Option<&std::path::Path>) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    let timeline = Timeline::load(path)?;
    let gpu = lab::gpu::Gpu::new(lab::gpu::instance(None), None)?;
    let statics = lab::frame::Statics::prepare(
        lab::scene::SceneId::from_resource("paper_ddgi.scene/ddgi-room")
            .ok_or_else(|| anyhow!("no DDGI room"))?,
    )?;
    let mut renderer = Renderer::new(gpu, statics, timeline.width, timeline.height)?;
    let mut problems = Vec::new();
    let mut beats = 0;
    for beat in (timeline.beats.iter()).filter(|b| b.kind == SceneType::ThreeD) {
        // Each 3D beat at its middle frame, with the recording's chrome.
        let frame = beat.start_frame + beat.frames / 2;
        let state = timeline.state_at(frame);
        let mut req = request(&state, &timeline);
        req.chrome = Chrome::Recording {
            timeline: &timeline,
            frame,
        };
        req.chapter_number = beat.chapter;
        let r = renderer.render_frame(req, None).report;
        beats += 1;
        if r.min_text_pt < MIN_TEXT_PT
            || r.label_overlaps > 0
            || r.labels_outside > 0
            || r.code_overflow > 0
            || r.readout_overflow > 0
            || r.formula_scale.is_some_and(|s| s < 1.0)
        {
            problems.push(json!({"beat": beat.id, "frame": frame, "minTextPt": r.min_text_pt, "labelOverlaps": r.label_overlaps, "labelsOutside": r.labels_outside, "codeOverflow": r.code_overflow, "readoutOverflow": r.readout_overflow, "formulaScale": r.formula_scale}));
        }
    }
    report.check(
        "every 3D beat of the timeline: text >= 24 px, labels inside and apart, listings, formulas, and readouts fit",
        problems.is_empty() && beats > 0,
        json!({"timeline": path, "sceneBeats": beats, "problems": problems}),
    );
    Ok(())
}
