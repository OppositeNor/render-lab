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

/// The keyframes that set `channel` in a clip: its last track on it, as playback lets a later track take a channel
/// over.
fn track_on<'a>(clip: &'a Clip, channel: &str) -> Option<&'a [crate::clip::Keyframe]> {
    clip.tracks.iter().rev().find_map(|t| match t {
        Track::Keys { channel: c, keys } if c == channel => Some(keys.as_slice()),
        _ => None,
    })
}

/// Where a clip leaves the progresses it moves partway through a step: each progress channel, by its last track,
/// with the value that track ends at.
fn partway(clip: &Clip) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = Vec::new();
    for track in &clip.tracks {
        let Track::Keys { channel, .. } = track else {
            continue;
        };
        if !channel.starts_with(crate::clip::PROGRESS) || out.iter().any(|(c, _)| c == channel) {
            continue;
        }
        let value = track_on(clip, channel)
            .and_then(<[_]>::last)
            .map(|k| k.value);
        if let Some(value) = value.filter(|v| (v - v.round()).abs() > WHOLE) {
            out.push((channel.clone(), value));
        }
    }
    out
}

/// The value a clip starts `channel` at: its first keyframe's, when that is at the clip's start.
fn starts_at(clip: &Clip, channel: &str) -> Option<f32> {
    track_on(clip, channel)?
        .first()
        .filter(|k| k.at <= 0.0)
        .map(|k| k.value)
}

/// The clip of a key that sets `channel`: of its clips at its own pace and over its words, the one played last.
fn writer(key: &Key, channel: &str) -> Option<std::sync::Arc<Clip>> {
    [&key.play_over, &key.play]
        .into_iter()
        .filter_map(|name| crate::script::runtime::clip(name.as_deref()?))
        .find(|c| track_on(c, channel).is_some())
}

/// A later key that moves a progress on, by index, with the clip it moves it by; or with none where the progress
/// stops being the same scene's.
type Next = (usize, Option<std::sync::Arc<Clip>>);

impl Timeline {
    /// What next moves `channel` after the key at `index`: the later key of its beat with a clip that sets it; or
    /// the key that switches the demonstration or is in a later beat, with no clip; or none.
    fn next_on(&self, index: usize, channel: &str) -> Option<Next> {
        let beat = self.beat_at(self.keys[index].frame).1;
        let end = beat.start_frame + beat.frames;
        for (j, later) in self.keys.iter().enumerate().skip(index + 1) {
            if later.demo.is_some() || later.frame >= end {
                // A new demonstration resets the progresses, and a later beat cuts to another scene.
                return Some((j, None));
            }
            if let Some(clip) = writer(later, channel) {
                return Some((j, Some(clip)));
            }
        }
        None
    }

    /// The key that continues `channel` from `value` after the key at `index`: the next key that moves it, when
    /// its clip (over words or at its own pace) starts it there.
    fn continued(&self, index: usize, channel: &str, value: f32) -> Option<usize> {
        match self.next_on(index, channel)? {
            (j, Some(next))
                if starts_at(&next, channel).is_some_and(|v| (v - value).abs() < JOINED) =>
            {
                Some(j)
            }
            _ => None,
        }
    }

    /// The frames the clip a key plays over its words is stretched over: its range's; or, when it leaves one
    /// progress partway through a step and the next clip on it starts it from there, until that clip starts, so
    /// the scene never stops partway through a step.
    pub(super) fn over_frames(&self, index: usize) -> u64 {
        let key = &self.keys[index];
        let Some(clip) = key
            .play_over
            .as_deref()
            .and_then(crate::script::runtime::clip)
        else {
            return key.blend;
        };
        match partway(&clip).as_slice() {
            [(channel, value)] => self
                .continued(index, channel, *value)
                .map_or(key.blend, |j| key.blend.max(self.keys[j].frame - key.frame)),
            _ => key.blend,
        }
    }

    /// The pieces of steps left stopped partway through a step for longer than a tenth of a second: a progress a
    /// clip played over words leaves partway, that no later clip starts from there, until the next clip on it,
    /// the demonstration's switch, or the end of its beat. A clip played at its own pace (`play`, a beat's
    /// opening) may set a scene partway through a step: that is where its story chose to hold it.
    pub fn held_steps(&self) -> Vec<HeldStep> {
        let fps = self.fps.max(1) as f32;
        let mut held = Vec::new();
        for (index, key) in self.keys.iter().enumerate() {
            let Some(clip) = key
                .play_over
                .as_deref()
                .and_then(crate::script::runtime::clip)
            else {
                continue;
            };
            let from = key.frame + self.over_frames(index);
            let beat = self.beat_at(key.frame).1;
            let end = beat.start_frame + beat.frames;
            for (channel, value) in partway(&clip) {
                // The progress stands there until the next clip on it, a switch, or the end of the key's beat.
                let (until, name) = match self.next_on(index, &channel) {
                    Some((j, moved)) => {
                        (self.keys[j].frame.min(end), moved.map(|c| c.name.clone()))
                    }
                    None => (end, None),
                };
                if until > from && (until - from) as f32 / fps > HELD_SECONDS {
                    held.push(HeldStep {
                        index,
                        clip: clip.name.clone(),
                        channel,
                        value,
                        from,
                        frames: until - from,
                        until: name,
                    });
                }
            }
        }
        held
    }
}
