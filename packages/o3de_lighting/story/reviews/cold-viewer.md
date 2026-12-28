# Cold-viewer review

A viewer who has not heard the narration, knows only the listener card (a graphics programmer: PBR forward
renderer, shadow maps, compute; new to O3DE), and sees each chapter's stills in order. The stills are labelled only
with the beat id, its start time, and the frame taken; no sentences, no storyboard, no sources. Flag kinds:
(1) cannot tell what the main subject is, or two things compete for it; (2) an object or mark is there but you cannot
say what it is; (3) the subject does not stand out, or is cut off, hidden, or too small to read; (4) a label, number
or formula cannot be read; (5) between two stills of the same beat you cannot tell what changed.

Reviewer: a separate pass of the story agent itself, 2026-12-24/28. No fresh subagent was available (`list_agents`:
all eight slots held by the eight story agents; this session's delegation depth is 0). The pass used fresh eyes as
far as an author can: for each chapter the stills were read on their own first (the `chNN-MM.png` sheets), then set
beside the narration at those times; that limitation is recorded here.

## What was looked at

- **First pass**: 102 beats, three stills each — 25%, 50% and 75% of the beat — at 1080p: the midpoints in
  `packages/o3de_lighting_narration/build/video/en/snapshots/` and the 25/75% frames in
  `packages/o3de_lighting/build/review/stills/`; read as per-chapter contact sheets
  (`build/review/sheets/chNN-MM.png`, 3 beats × 3 stills per sheet, labelled beat, start time and quartile). The
  zh-CN edition uses the same shots (only the narration's timing differs), so the English stills cover both.
- **Changed beats (current storyboard)**: the 28 beats whose narration, cues or headings changed in this
  validation pass were re-rendered on the prepared timeline at 20/55/85% (`build/review/stills2/`, sheets in
  `build/review/sheets2/chg-NN.png`), 103 frames including the extra frames below.
- **Extra frames for animations the three-still sample misses**: c1-pipeline's resolve-difference view (frames
  2150, 2300, 2450, 2550, 2650 — the whole view, sentences 5–7, and the return to final) and c8-foliage's camera
  swing behind the leaf (112800, 112880, 112900 — the shading normal's flip).
- **Final batch (2026-12-28, Lead-run on the NVIDIA RTX GPU)**: `build/reviews/stills3/` (30 frames; sheet
  `build/reviews/stills3-sheet.png`): 18 beat frames for c1-stencil, c2-why, c4-multi, c5-blur, c6-findings and
  c7-samples plus 12 sentence frames located by the timeline's captions. Two of the 12 sentence targets resolved to
  their beat's first caption by the plan's caption fallback (c4-multi s5 -> f64820 instead of 65214; c7-samples s13
  -> f97276 instead of 98854), so those two text-only sentences were not looked at in their own frames; their
  adjacent frames and the selftest's 80-scene-beat layout check (0 problems) cover them. Recorded as `cv18`.
- A three-still sample cannot show every fast or late-beat change (e.g. c4-d's D view is shown only at the end of
  its beat, and the leaf's flip is a swing inside one sentence); those were checked with the extra frames, and this
  limit is why the review also kept the beat-by-beat sentence check below.

## What a stranger sees, chapter by chapter

- **1 Where the lighting runs** — the room assembled from pieces (dark, lit, sky, reflections, AO), then pass
  boxes and their pictures, then the same room as five false-colour targets and decode views. Most of it reads from
  the titles and the readout. The one unexplained frame was the dark room with thin outlines in c1-pipeline
  (cv1, fixed). The frame diagrams (c1-map-*) are dense but every box is titled and the lit box is clear.
- **2 Direct light** — a tile count heat map beside the lit room, a zoomed tile of pixels, a mask, depth bins,
  tiles and lists; the titles ("lights per tile", "Depth bins per tile", "Light lists of the picked tile") and the
  readouts carry them. The bin-count claim was verified from the still itself (see below).
- **3 The surface** — a sphere with vectors beside a struct readout and a code panel, then the albedo/F0/roughness/
  AO/decal views; the vector labels and the readout rows are readable, and the struct title names the function.
- **4 The BRDF** — vectors and a lobe, then D/G/F/response views as false-colour rooms, a look-up texture, a
  multiscatter red-out, and four models. The false-colour views are named by the sentence at that time and the
  formula's term is lit (cv3–cv5); the look-up texture and its ring are read by their captions.
- **5 Shadows** — a tabletop room, cascade slices, a cascade map in a corner, the shadow buffer and blur insets,
  the illustrated atlas on the back wall, and boxes with the sphere light's frusta. The "stepped"/"softened"
  labels, "atlas slice 0/1/2" and "in shadow" make the views readable.
- **6 Indirect light** — cubemap crosses with titles, a mirror sphere, probe boxes, a probe cubemap unfolded,
  a blended room and a grey-finding frame. The crosses are titled and the ring marks the lookup; the probe stencil
  and weight views (cv6) are read from the counts in their captions and the wireframe boxes labelled probe 1/2.
- **7 Occlusion** — the teapot foot in close-up, an SSAO stage inset, 52 sample dots, a radius sweep, three
  SSAO stage insets and the modulated room. The three insets share a title (cv10); each appears with its own
  sentence and the last three sentences mark them raw/blurred/upsampled.
- **8 Light through surfaces** — the backlit teapot, its thin/thick glow, a cascade map inset with rings, the
  leaf rectangle with its two normals, and an SSS chart by the teapot. The leaf is schematic (cv8); the cascade
  inset is small and dark (cv9).
- **9 Terrain and hair** — the hills in their own pale green, clipmap rings labelled by level, an albedo inset, a
  normal-error heat view, and three large hair lobes with R/TT/TRT, the strand and the light. The terrain readout
  lists the macro values.
- **10 One pixel, traced back** — the frame diagram, then the room with the depth/shadow/target insets stepping
  through P's path, the room again, and the sources card. The diagram and the insets are titled.

## Flags and dispositions

Each is a ledger row in `notes.md` (`cv1`…`cv17`). "Answered" means the sentence at that still names or explains
what the flag points at; "fixed" means this pass changed the storyboard, cues or stills.

| # | Sev | Beat | Later stills / what a stranger sees | Kind | Answer |
|---|---|---|---|---|---|
| cv1 | P0 | c1-pipeline | 3/3 frame: a dark blue room with thin pale outlines; the sentence is about two samples per pixel; nothing names the view or the outlines. | 1, 2, 5 | **fixed**: two sentences added ("It combines the specular samples with a custom filter instead of a plain average." / "The bright outlines show where that filter changes the light, drawn from zero to ten percent."), callout `msaa-resolve-custom`, density 0.3 → 0.4. Verified in the new stills: f2300/f2450 show the caption and the `MSAAResolveCustom.azsl · MSAAResolveCustom MainPS` callout over the outlines; f2650 returns to the lit room. |
| cv2 | P2 | c1-targets | Late in the beat four target insets and the readout fill the screen; the normal view (the subject) has three neighbours. | 1 | kept: the beat's subject is the set of five targets ("Five targets, not one colour"); every inset is titled with its name and format, the readout lists the five, and the normal view is the only false-colour panel, so the subject stands out. |
| cv3 | P2 | c4-g | 1/3: the room is yellow/green with a pink oval labelled "specular × N·V"; no legend for the tint. | 2 | answered: the sentences name G and that it falls at grazing angles; G's term is lit in the formula card and `g = 0.5 / max(gv + gl, 1e-8)` is highlighted; the callout is `Ggx.azsli · GeometricShadowingMaskingGGXCorrelated`; the pink oval is the labelled specular lobe. |
| cv4 | P2 | c4-diffuse | 2/3: the room turns near-white; the sentence says the diffuse light is scaled by the diffuse response, then that the response is one minus a Fresnel term. | 2 | answered: the sentence names the response and defines it (1 − Fresnel); the switch from the N·L heat map to the response is the change being described; the readout is the code panel, so the value is not shown numerically. |
| cv5 | P2 | c4-default | 1–2/3: the room is a nearly uniform dark blue with vectors and the readout; the multiscatter view is on. | 1, 2 | answered by the readout and formula: `compensation (1.000, 1.000, 1.000)` and the red note "Compensation off: specular is single scattering"; the formula card gives `comp = 1 + F0(1/(A+B) − 1)`; the sentences say the option loads false. |
| cv6 | P2 | c6-probe | 2–3/3: the room is dark blue with teal surfaces and labelled probe boxes; the stencil view's colours are not stated. | 2 | answered: the sentences give the counts (every mesh starts with three; each inner box that holds the surface adds one); the boxes are labelled probe 1/2; the inner box grows and the teal region grows (the `probeInnerScale` glide). |
| cv7 | P2 | c2-falloff | 1/3: a dark room with a bright pool around the light, a formula and a readout; the ramp is not stated. | 2 | answered: the sentence describes the intensity's falloff and its window; the readout is `SimplePointLightUtil` with the formula and values; the pool is the light's reach. |
| cv8 | P1 | c8-foliage | 3/3: a green wireframe rectangle over the sphere/teapot, arrows labelled vertex normal and shading normal. | 2, 3 | answered: the rectangle is labelled "double-sided leaf" and the two arrows are labelled; the camera swings behind it (extra frames 112800→112900) and the shading normal flips to the other side while the vertex normal stays — the change the sentences describe. The leaf is schematic (an outline, not a surface); the labels carry it. |
| cv9 | P1 | c8-thickness | 1–3/3: a small, dark cascade-map inset with rings; the two depths (P and the sun-facing side) are stated, not read. | 1, 3 | kept: the inset is the chain's own cascade view; the ring marks P in the slices; the narration states the relation ("the two depths differ by the thickness") and the readout gives the formula. A numeric sun-lit thickness row is not printed (the transmission rows cover the sphere-light case), recorded as a lab limit. |
| cv10 | P1 | c7-output | 2/3: three insets all titled "SSAO stage" appear before they are named. | 2, 5 | answered: each appears with its own sentence (raw output, after the depth-aware blur, after the upsample); the last three sentences mark and name them (raw, blurred, upsampled), and the three pictures differ visibly (noise, blurred, full-res). The shared title is a P2 polish item; kept. |
| cv11 | P2 | c6-diffuse | 2–3/3: the room goes dark for the middle of the beat; the sentence is about the stencil. | 5 | answered: the dark room is the forward-only view the opening introduced (c1-open.3 "Right now we see only the light that the forward pass computed itself"); the diffuse cubemap and stencil insets stay on screen and the sentence says the pass runs only on stencil-128 pixels. |
| cv12 | P2 | c1-prepass | 3/3: the walls fade and the outdoor field shows; the inset marks "nothing drawn". | 5 | answered: the sentence is about no mesh being drawn, as in the sky; the inset marks the sky "nothing drawn"; the walls return after. |
| cv13 | P2 | c3-aa | 1/3: the sphere is far and small; the highlight is a few pixels. | 3 | kept: the first sentence is about a far, smooth sphere whose highlight is under a pixel; the camera moves in as the beat goes; the readout lists roughness and the added roughness. |
| cv14 | P2 | c3-inputs, c4-* | Code panel + formula card + readout + 3D scene at once; the code panel is dense. | 1 | kept: the beat is the material's inputs becoming the Surface; the readout lists them and the highlighted code line is the one the sentence names; the scene with N/L/V/H is the subject; the reading sentences come later in the chapter. |
| cv15 | P2 | c1-map-* | The frame diagram's boxes carry small function names. | 4 | kept: every label is at least 24 px (selftest) and the lit box is clear; the diagram is a map, not the worked example; the same passes are shown large in their chapters. |
| cv16 | P2 | c4-d | The D view appears only at the end of the beat, when the sentence says D is brightest where H meets the normal. | 5 | kept: the caption names the view when it appears, and the formula card and the lobe are on screen before it; the beat's purpose is the lobe's shape, which the earlier stills show. |
| cv17 | P2 | c1-map-*, c2-* | The 2D diagrams' annotations are dense; the tighter boxes carry several labels. | 4 | kept: every drawn callout is in the still and the labels are readable; the 9 diagram callouts the lab cannot draw are recorded in the ledger's `x1`, not hidden. |

## Verified, no flag

- **c2-bins "Most tiles cover one surface and keep a single bin."** A stranger can check this from the still: the
  `Depth bins per tile` inset is dark blue (one bin) over the room and bright only along the sphere's arch and the
  box's edge; the readout at the same beat gives tile (25, 20) zNear…zFar 8.56…8.62 m, 1 bin; tile (8, 33)
  9.14…9.43 m, 1 bin; tile (9, 33) 9.12…9.29 m, 1 bin. (This was the Nov 24 "needs investigation" row; the still
  settles it, and the numbers match `views-tiles.wgsl`'s mode 2.)
- **c8-foliage's flip** is visible: at frame 112800 (camera in front) the grey vertex-normal arrow and the green
  shading-normal arrow point the same way; at 112880/112900 (camera behind) the grey arrow stays left while the
  green arrow points right.
- **c2-bins, c7-output, c8-sss, c9-fixed and the other changed beats** were re-checked in `sheets2`: the captions
  and insets match the new sentences (c8-sss' split "A compute pass then blurs the diffuse light." / "The blur
  follows a curve of how far light travels under the surface."; c9-fixed's merged sentence under the
  `multiscatterRange` sweep; c1-pipeline's resolve view above).

## What works

The title line (chapter, beat headline, caption), the callouts naming the source line, the inset titles with their
formats, and the readouts do most of the work of reading a frame without the narration; where a whole-frame
false-colour view is used it is accompanied by a formula card with the term lit, a callout, or a count. The one
frame that had none of these was c1-pipeline's resolve-difference view, and that is fixed. No label was found
unreadable at 1080p (the selftest's 24 px minimum holds), no subject was found hidden by a wall, panel or inset in
the current stills, and no beat was found where the picture holds still while its sentences move on.
