# Story review tools

[Usage](../usage.md#mcp) · [简体中文](story.zh-CN.md)

These tools run the checkout's [video scripts](../../tools/video/README.md) with Python 3.11 or later.
Use the source package ID, for example `godot_ssr`, and a beat ID such as `c1-adds`.

| Tool | Result |
| --- | --- |
| `beat_explain(package, beat)` | English sentences, cues in source order, the channels they write and take over, and frame numbers when prepared |
| `animation_density(package)` | Animation counts and gaps by chapter and beat, or a notice if the English timeline is missing |
| `narration_lint(package, lang)` | Sentence measurements and flags for `en` (default) or `zh-CN` |
| `prepared_compare(before, after)` | Differences between two local directories saved with `tools/video/compare.py save` |
| `beat_preview(package, beat)` | English preview frames in index order, each with its frame number, filename and reason |

The four reports can run during a draw. They preserve the script's `stdout`, `stderr` and
`exitCode`. A nonzero exit sets `isError` and keeps the report, including any differences or density findings.

A preview joins the GPU queue. It needs the video environment and cached narration and word timings
for the whole English edition. It uses the running lab's binary and prepares a temporary timeline.
The result includes `frames`, full-size `originals` paths valid until server shutdown, and one PNG per frame.
An optional `max_side` limits the returned images in pixels and requires Pillow. Run full builds separately.
