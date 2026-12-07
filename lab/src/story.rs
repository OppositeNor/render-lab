//! GPU-free story preflight and final timeline checks. These consume data;
//! they never execute an action, synthesize speech, or render a frame.

use crate::animation::{Ease, Motion};
use crate::investigation;
use crate::shot::{Cue, CueChecks, CueProblem, Timeline, TimelineCueProblem};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    file: Option<String>,
    line: Option<u32>,
    column: Option<u32>,
    end_line: Option<u32>,
    end_column: Option<u32>,
    fallback: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Context {
    #[serde(default)]
    source: Source,
    beat: Option<String>,
    chapter: Option<String>,
    paragraph: Option<u32>,
    piece: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Diagnostic {
    code: String,
    severity: &'static str,
    #[serde(flatten)]
    source: Source,
    beat: Option<String>,
    chapter: Option<String>,
    paragraph: Option<u32>,
    piece: Option<u32>,
    field: String,
    message: String,
}

impl Diagnostic {
    fn new(context: &Context, code: &str, field: &str, message: String) -> Self {
        Self {
            code: code.into(),
            severity: "error",
            source: context.source.clone(),
            beat: context.beat.clone(),
            chapter: context.chapter.clone(),
            paragraph: context.paragraph,
            piece: context.piece,
            field: field.into(),
            message,
        }
    }

    fn problem(context: &Context, problem: CueProblem) -> Self {
        Self::new(context, problem.code, &problem.field, problem.message)
    }

    fn warning(context: &Context, problem: CueProblem) -> Self {
        let mut diagnostic = Self::problem(context, problem);
        diagnostic.severity = "warning";
        diagnostic
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    render_lab_story_check: u32,
    pub ok: bool,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Boundary {
    Beat,
    Sentence,
}

/// A duration remains symbolic until measured speech is available.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Length {
    Seconds(f32),
    Boundary(Boundary),
}

impl Length {
    fn check(&self, context: &Context) -> Result<(), String> {
        match self {
            Self::Seconds(s) => {
                crate::animation::seconds_problem(*s).map_or(Ok(()), |e| Err(e.into()))
            }
            Self::Boundary(Boundary::Sentence) if context.paragraph.is_none() => Err(
                "a beat's opening cue has no sentence boundary; use beat or numeric seconds".into(),
            ),
            _ => Ok(()),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UntimedKey {
    #[serde(default)]
    delay: f64,
    #[serde(default)]
    blend: f64,
    #[serde(default, rename = "ease")]
    _ease: Ease,
    #[serde(default)]
    animate: Vec<Motion<Length>>,
    #[serde(flatten)]
    cue: Cue,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(flatten)]
    context: Context,
    key: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Story {
    render_lab_story: u32,
    cues: Vec<Entry>,
}

#[allow(clippy::result_large_err)] // one diagnostic, once per check
fn untimed(input: &str) -> Result<Vec<Diagnostic>, Diagnostic> {
    let story: Story = serde_json::from_str(input).map_err(|e| {
        Diagnostic::new(&Context::default(), "story.schema", "story", e.to_string())
    })?;
    if story.render_lab_story != 1 {
        return Err(Diagnostic::new(
            &Context::default(),
            "story.version",
            "renderLabStory",
            "expected renderLabStory = 1".into(),
        ));
    }
    let mut checks = CueChecks::default();
    let mut warnings = Vec::new();
    let mut entries = Vec::new();
    let mut played: Vec<String> = Vec::new();
    for entry in story.cues {
        crate::story_refs::check_options(&entry.key)
            .map_err(|e| Diagnostic::problem(&entry.context, e))?;
        let key: UntimedKey = serde_json::from_value(entry.key)
            .map_err(|e| Diagnostic::new(&entry.context, "story.key", "key", e.to_string()))?;
        checks.declare(&key.cue);
        played.extend(key.cue.play.iter().chain(&key.cue.play_over).cloned());
        entries.push((entry.context, key));
    }
    for (context, key) in entries {
        let at = &context;
        for (field, value) in [("delay", key.delay), ("blend", key.blend)] {
            if !value.is_finite() || value < 0.0 {
                return Err(Diagnostic::new(
                    at,
                    "story.time",
                    field,
                    format!("{field} must be finite and nonnegative seconds"),
                ));
            }
        }
        checks
            .check(&key.cue)
            .map_err(|e| Diagnostic::problem(at, e))?;
        warnings.extend(
            checks
                .take_warnings()
                .into_iter()
                .map(|w| Diagnostic::warning(at, w)),
        );
        key.cue
            .check_motions(&key.animate)
            .map_err(|e| Diagnostic::problem(at, e))?;
        for motion in &key.animate {
            if let Some(length) = motion.seconds() {
                length.check(at).map_err(|e| {
                    Diagnostic::new(at, "story.motion.length", "animate.seconds", e)
                })?;
            }
        }
    }
    warnings.extend(unplayed_clips(&played));
    Ok(warnings)
}

/// A warning for each clip a script declares that the story never plays and no demonstration lists
/// (`clips = […]`): one nothing shows. An animation hook's own clip is the hook's, and is left out.
fn unplayed_clips(played: &[String]) -> Vec<Diagnostic> {
    let listed: Vec<&str> = investigation::current()
        .demo_specs()
        .map(|d| {
            d.specs
                .iter()
                .flat_map(|s| s.clips.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    let hooks = crate::script::runtime::animations();
    crate::script::runtime::clips()
        .iter()
        .filter(|c| !hooks.contains(&c.name))
        .filter(|c| !played.contains(&c.name) && !listed.contains(&c.name.as_str()))
        .map(|c| {
            // The clip's place is its package's scripts, which `render-lab clips` lists.
            let scripts = Context {
                source: Source {
                    file: Some(format!(
                        "{}'s scripts",
                        investigation::current().package().unwrap_or("render_lab")
                    )),
                    ..Source::default()
                },
                ..Context::default()
            };
            Diagnostic::warning(
                &scripts,
                CueProblem::new(
                    "story.clip.unused",
                    "play",
                    format!(
                        "the clip `{}` is played by no cue of the story and listed by no demonstration",
                        c.name
                    ),
                ),
            )
        })
        .collect()
}

#[allow(clippy::result_large_err)] // one diagnostic, once per check
fn timeline(input: &str) -> Result<Vec<Diagnostic>, Diagnostic> {
    let mut data: serde_json::Value = serde_json::from_str(input).map_err(|e| {
        Diagnostic::new(
            &Context::default(),
            "timeline.schema",
            "timeline",
            e.to_string(),
        )
    })?;
    // A raw timeline is also accepted, e.g. `story check --timeline timeline.json`.
    let provenance: Vec<Context> = if data.get("timeline").is_some() {
        let contexts = serde_json::from_value(data["provenance"].take()).map_err(|e| {
            Diagnostic::new(
                &Context::default(),
                "timeline.provenance",
                "provenance",
                e.to_string(),
            )
        })?;
        data = data["timeline"].take();
        contexts
    } else {
        Vec::new()
    };
    if let Some(keys) = data.get("keys").and_then(serde_json::Value::as_array) {
        for (index, key) in keys.iter().enumerate() {
            let context = provenance.get(index).cloned().unwrap_or_default();
            crate::story_refs::check_options(key).map_err(|e| Diagnostic::problem(&context, e))?;
        }
    }
    let timeline: Timeline = serde_json::from_value(data).map_err(|e| {
        Diagnostic::new(
            &Context::default(),
            "timeline.schema",
            "timeline",
            e.to_string(),
        )
    })?;
    // Keep original indices for the sidecar, even when accepting unsorted keys.
    let mut order: Vec<usize> = (0..timeline.keys.len()).collect();
    order.sort_by_key(|&i| timeline.keys[i].frame);
    let mut sorted = timeline.clone();
    sorted.keys.sort_by_key(|k| k.frame);
    let warnings = sorted.validate_diagnostics().map_err(|error| {
        if let Some(key) = error.downcast_ref::<TimelineCueProblem>() {
            let mut context = provenance
                .get(order[key.index])
                .cloned()
                .unwrap_or_default();
            if context.beat.is_none() {
                context.beat = key.source.clone();
            }
            Diagnostic::new(
                &context,
                key.problem.code,
                &key.problem.field,
                error.to_string(),
            )
        } else {
            Diagnostic::new(
                &Context::default(),
                "timeline.invalid",
                "timeline",
                error.to_string(),
            )
        }
    })?;
    held_step(&sorted, &provenance, &order)?;
    Ok(warnings
        .into_iter()
        .map(|(index, warning)| {
            let mut context = provenance.get(order[index]).cloned().unwrap_or_default();
            if context.beat.is_none() {
                context.beat = sorted.keys[index].source.clone();
            }
            Diagnostic::warning(&context, warning)
        })
        .collect())
}

/// The first piece of a math scene's step the timeline leaves stopped partway through the step (src/shot/steps.rs),
/// refused: it would show a half-drawn picture until the scene moves on.
#[allow(clippy::result_large_err)] // one diagnostic, once per check
fn held_step(sorted: &Timeline, provenance: &[Context], order: &[usize]) -> Result<(), Diagnostic> {
    let Some(held) = sorted.held_steps().into_iter().next() else {
        return Ok(());
    };
    let mut context = provenance
        .get(order[held.index])
        .cloned()
        .unwrap_or_default();
    if context.beat.is_none() {
        context.beat = sorted.keys[held.index].source.clone();
    }
    let until = held
        .until
        .map_or("until its beat or demonstration ends".to_string(), |n| {
            format!("until `{n}`")
        });
    Err(Diagnostic::new(
        &context,
        "story.clip.held",
        "playOver",
        format!(
            "`{}` stops `{}` at {:.2}, partway through step {}, for {:.2} s from frame {} {until}: play the step \
             on from there over the next words (a clip that starts at {:.2}), or end the piece on a whole step",
            held.clip,
            held.channel,
            held.value,
            held.value.floor() as i64 + 1,
            held.frames as f32 / sorted.fps.max(1) as f32,
            held.from,
            held.value,
        ),
    ))
}

pub(crate) fn check(input: &str, full_timeline: bool) -> Report {
    let result = if full_timeline {
        timeline(input)
    } else {
        untimed(input)
    };
    let ok = result.is_ok();
    Report {
        render_lab_story_check: 1,
        ok,
        diagnostics: result.unwrap_or_else(|error| vec![error]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbolic_and_runtime_waves_can_omit_seconds() {
        let wave = r#"{"wave":{"param":"camera.yaw","amplitude":1,"period":2}}"#;
        assert!(
            serde_json::from_str::<Motion>(wave)
                .unwrap()
                .seconds()
                .is_none()
        );
        assert!(
            serde_json::from_str::<Motion<Length>>(wave)
                .unwrap()
                .seconds()
                .is_none()
        );
    }

    #[test]
    fn cue_and_timeline_fields_are_checked_after_flattening() {
        let key = r#"{"frame":3,"blend":2,"camera":{"yaw":4},"panel":"hidden"}"#;
        let parsed: crate::shot::Key = serde_json::from_str(key).unwrap();
        assert_eq!(parsed.frame, 3);
        assert_eq!(parsed.camera.as_ref().unwrap().yaw, Some(4.0));
        assert!(serde_json::from_str::<crate::shot::Key>(r#"{"frame":0,"typo":1}"#).is_err());
        assert!(serde_json::from_str::<crate::shot::Key>(r#"{"camera":{"yaw":4}}"#).is_err());
        assert!(serde_json::from_str::<UntimedKey>(r#"{"delay":0.5,"camera":{"yaw":4}}"#).is_ok());
        assert!(serde_json::from_str::<UntimedKey>(r#"{"frame":0}"#).is_err());
        assert!(serde_json::from_str::<UntimedKey>(r#"{"typo":0}"#).is_err());
    }
}
