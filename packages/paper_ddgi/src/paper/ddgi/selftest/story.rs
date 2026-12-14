//! The narrated timeline (`selftest --timeline`): every 3D beat drawn at its middle frame, as the recording draws
//! it, and its text, labels, listings, formulas, and readouts checked for size and fit.

use anyhow::{Result, anyhow};
use lab::renderer::Renderer;
use lab::shot::Timeline;
use lab::utility::selftest::{Report, check_beats};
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
    let found = check_beats(&mut renderer, &timeline, false);
    let problems: Vec<_> = (found.misfits.iter())
        .map(|m| {
            let r = &m.report;
            json!({"beat": m.beat, "frame": m.frame, "minTextPt": r.min_text_pt, "labelOverlaps": r.label_overlaps, "labelsOutside": r.labels_outside, "codeOverflow": r.code_overflow, "readoutOverflow": r.readout_overflow, "formulaScale": r.formula_scale})
        })
        .collect();
    report.check(
        "every 3D beat of the timeline: text >= 24 px, labels inside and apart, listings, formulas, and readouts fit",
        problems.is_empty() && found.beats > 0,
        json!({"timeline": path, "sceneBeats": found.beats, "problems": problems}),
    );
    Ok(())
}
