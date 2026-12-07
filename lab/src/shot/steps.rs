//! A math scene's steps played in pieces. A storyboard may play one step of a scene's progress in several clips,
//! each over its own words (`stepClip "wrs" 9 0.0 0.4`, then `0.4 0.75`). Where a whole step ends the scene is at
//! rest (render_lab_math's `scoreAt` lets no change run across a step's start), but a piece that stops partway can
//! stop in the middle of an animation. So a piece that a later one continues runs on until that one starts, and
//! the story's check refuses a piece left stopped partway (`held_steps`, `render-lab story check --timeline`).

use super::*;
use crate::clip::{Clip, Track};

/// How far from a whole step a progress must be to stop partway through one.
const WHOLE: f32 = 1e-3;
/// How close two progresses must be for one clip to continue another.
const JOINED: f32 = 1e-4;
/// How long (in seconds) a piece may stand partway through a step before the scene shows it stopped.
const HELD_SECONDS: f32 = 0.1;

/// A piece of a step left stopped partway through it: the key at `index` plays `clip`, which leaves `channel` at
/// `value` at frame `from`; it stays there for `frames`, until `until` (the clip that moves it on, if any).
#[derive(Clone, Debug, PartialEq)]
pub struct HeldStep {
    pub index: usize,
    pub clip: String,
    pub channel: String,
    pub value: f32,
    pub from: u64,
    pub frames: u64,
    pub until: Option<String>,
}

/// Where a piece of a step ends: the progress channel and value a clip moves only one progress through, when it
/// leaves it partway through a step.
fn partway(clip: &Clip) -> Option<(&str, f32)> {
    let [Track::Keys { channel, keys }] = clip.tracks.as_slice() else {
        return None;
    };
    let value = keys.last()?.value;
    (channel.starts_with(crate::clip::PROGRESS) && (value - value.round()).abs() > WHOLE)
        .then_some((channel.as_str(), value))
}

/// The value a clip starts `channel` at: its first keyframe's, when it is at its start.
fn starts_at(clip: &Clip, channel: &str) -> Option<f32> {
    clip.tracks.iter().find_map(|t| match t {
        Track::Keys { channel: c, keys } if c == channel => {
            keys.first().filter(|k| k.at <= 0.0).map(|k| k.value)
        }
        _ => None,
    })
}

/// The clips a key plays, at its own pace and over its words.
fn played(key: &Key) -> impl Iterator<Item = (std::sync::Arc<Clip>, bool)> + '_ {
    [(&key.play, false), (&key.play_over, true)]
        .into_iter()
        .filter_map(|(name, over)| Some((crate::script::runtime::clip(name.as_deref()?)?, over)))
}

/// A later key that moves a progress, by index: with the clip it moves it by and whether that clip plays over
/// words, or with none where the progress stops being the same scene's.
type Next = (usize, Option<(std::sync::Arc<Clip>, bool)>);

impl Timeline {
    /// What next moves `channel` after the key at `index`: the later key of its beat whose clip does; or the key
    /// that switches the demonstration or starts another beat, with no clip; or none.
    fn next_on(&self, index: usize, channel: &str) -> Option<Next> {
        let key = &self.keys[index];
        for (j, later) in self.keys.iter().enumerate().skip(index + 1) {
            if later.demo.is_some() || later.source != key.source {
                // A new demonstration resets the progresses, and a new beat cuts to another scene.
                return Some((j, None));
            }
            let moves = played(later).find(|(c, _)| {
                c.tracks
                    .iter()
                    .any(|t| matches!(t, Track::Keys { channel: c, .. } if c == channel))
            });
            if moves.is_some() {
                return Some((j, moves));
            }
        }
        None
    }

    /// The frames the clip a key plays over its words is stretched over: its range's; or, when it stops partway
    /// through a step and the next clip on that progress plays the step on from there over its own words, until
    /// that clip starts, so the scene never stops partway through a step.
    pub(super) fn over_frames(&self, index: usize) -> u64 {
        let key = &self.keys[index];
        let Some(clip) = key
            .play_over
            .as_deref()
            .and_then(crate::script::runtime::clip)
        else {
            return key.blend;
        };
        let Some((channel, value)) = partway(&clip) else {
            return key.blend;
        };
        match self.next_on(index, channel) {
            Some((j, Some((next, true))))
                if starts_at(&next, channel).is_some_and(|v| (v - value).abs() < JOINED) =>
            {
                key.blend.max(self.keys[j].frame - key.frame)
            }
            _ => key.blend,
        }
    }

    /// The pieces of steps left stopped partway through a step for longer than a tenth of a second: a clip played
    /// over words that no later piece continues (or not from where it stopped), until the next clip on its
    /// progress, the demonstration's switch, or the end of its beat. A clip played at its own pace (`play`, a
    /// beat's opening) may set a scene partway through a step: that is where its story chose to hold it.
    pub fn held_steps(&self) -> Vec<HeldStep> {
        let limit = (HELD_SECONDS * self.fps as f32).round() as u64;
        let mut held = Vec::new();
        for (index, key) in self.keys.iter().enumerate() {
            let Some(clip) = key
                .play_over
                .as_deref()
                .and_then(crate::script::runtime::clip)
            else {
                continue;
            };
            let Some((channel, value)) = partway(&clip) else {
                continue;
            };
            let from = key.frame + self.over_frames(index);
            // The progress stands there until the next clip on it, a switch, or the end of the key's beat.
            let beat = self.beat_at(key.frame).1;
            let end = beat.start_frame + beat.frames;
            let (until, name) = match self.next_on(index, channel) {
                Some((j, moved)) => (
                    self.keys[j].frame.min(end),
                    moved.map(|(c, _)| c.name.clone()),
                ),
                None => (end, None),
            };
            if until > from + limit {
                held.push(HeldStep {
                    index,
                    clip: clip.name.clone(),
                    channel: channel.to_string(),
                    value,
                    from,
                    frames: until - from,
                    until: name,
                });
            }
        }
        held
    }
}
