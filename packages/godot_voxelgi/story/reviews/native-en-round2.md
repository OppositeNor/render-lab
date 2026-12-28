# Native-English check, round 2 (current narration)

Date: 2026-12-24. Reviewer: the story agent, as a separate pass (subagents at capacity). The 2026-11-23
native-English reviews (`native-en-ch1-3.md`, `-ch4-6.md`, `-ch7-9.md`) were made on the pre-revision
narration; this pass reads the current narration as heard and confirms whether it reads naturally.
The earlier suggestions were checked against the current text: the ones the reviewer marked as real
ways to improve were applied or matched by the rewrite (for example "Every pixel then reads that
light back through a few cones", "the opaque pass ... shades the scene's solid surfaces", "the
other settings come up in the chapters that use them", "the first record holds its eight children's
indices, in thirty-two bytes", "At most thirty-two lights take part, which is the engine's limit",
"Not changed: the graphics card" -> the narration keeps "graphics card"/"processor"; see kept below).

Read as a native speaker, the current narration is natural. Items found, all P2; none changes what a
viewer understands:

| Beat | Wording | Note | Decision |
|---|---|---|---|
| c1-gate | "No project setting turns VoxelGI on, but one does change its result. It picks..." | "one does" is a standard ellipsis; "It" points at that setting; the echo of the previous "No project setting" is deliberate. | kept |
| c2-material | "the exposure in the VoxelGI's camera attributes" | "camera attributes" is Godot's class name (`CameraAttributes`), not a general phrase; the new clause says what it does ("matches that camera's exposure"). | fixed in this pass (the gloss) |
| c5-march | "never gets that opaque" | Colloquial but clear; it refers back to "ninety-five percent opaque". | kept |
| c8-panel | "The row called scene pass" | The row is literally named `scene pass`; "called" is right, though "the row named scene pass" was also fine. | kept |
| c9-recap | "The light keeps no detail finer than a cell", "In return, a pixel needs only a few cone samples." | Plain and natural; "In return" carries the trade. | kept |
| throughout | "graphics card" / "processor" vs "GPU" / "CPU" | The earlier habit note preferred GPU/CPU. The film's register keeps the words; the listener card knows both. | kept (the 2026-11-23 native file listed it as a habit, not a fault) |

Nothing P0 or P1; no sentence reads as non-native in the current text.
