# Cold listener, English, round 3

Date: 2026-12-24. Reviewer: the story agent, as a separate pass (subagents were at capacity). Method as
in rounds 1 and 2: the current prepared English narration (`build/timelines/en/timeline.json`), heard
sentence by sentence against the listener card; only flags are listed. Kinds: 1 lost a reference, 2
undefined or stale term, 3 re-parse, 4 fact without reason, 5 two or more new ideas, 6 lost thread.
The chapter passes when no kind 1, 2, 3 or 6 is left and each kind 4 and 5 is fixed or answered by the
picture.

Round 2's 71 flags were re-heard against the current text: all 71 are resolved. Three deserve a
note on how:
- c1-map-bake #4 (kind 5): the octree's name is now its own sentence ("This tree is called an
  octree."); the tree and its eight-way split stay one mechanism.
- c9-recap #9 (kind 6): the trade list keeps one cost per sentence with its verb, and the cell-size
  sentence is linked to the next ("And the cones read coarse averages of those cells, so they lose
  thin detail").
- c2-material #6 (kind 4): exposure "why does it matter"; fixed in this pass by naming the camera
  attributes and the effect (see below).

New flags in this round:

| Beat | Sentence | Kinds | What I lost | Fix |
|---|---|---|---|---|
| c2-material | "The emission is also scaled by the exposure from the VoxelGI's own camera settings, which is one when it has none." | 1, 4 | "the VoxelGI's own camera settings" is a thing I have not heard of, and if it is one here, why mention it? | **Fixed:** "The emission is also scaled by the exposure in the VoxelGI's camera attributes, so it matches that camera's exposure, or one when none are set." (The attribute's effect is stated; the term is the engine's class name.) |

Notes, not flags:
- c1-gate: "No project setting turns VoxelGI on, but one does change its result. It picks..." — "one" and
  "It" both point at the setting; clear, though it echoes the earlier "No project setting" sentence.
  Left as written: the echo is the point (nothing gates VoxelGI, yet one setting changes how it runs).
- c5-march "never gets that opaque" refers to the 95% stated two sentences earlier; the readout now
  says "cone 6: 11 steps, alpha 0.64" and "weight 0.15" (the label "co..." was fixed in the cold-viewer
  pass).
- c8-cache "Four rows appear": the four light passes; a snapshot's readout showed an extra
  `voxelgiSdfUploadCS` row because a standalone frame re-uploads the bake (lab recording artifact, not
  a listener issue; see notes).
- The c8-panel sentence "It takes most of the frame." was removed (cold-viewer / fact flag), so
  nothing on the listener side changes there.
