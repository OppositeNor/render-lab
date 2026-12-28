# DDGI: cold-viewer review (2026-12-24)

A fresh pass over the story's pictures without the narration. The 2026-12-06 Phase 7 reviews did not include a
cold-viewer pass; this is that pass. The material is the per-chapter contact sheets in
`build/reviews/stills/chapter-*.png`, composed from the beat-midpoint stills (one per beat): 12 English beat stills
re-rendered on 2026-12-24 and the Chinese edition's 47 remaining beat stills of the previous build. The two editions
share the shots and cues and differ only in on-screen language, so the pictures, layout, subjects, insets and
readability at the same sizes are the same; the English labels were checked from the storyboard's text keys and the
English stills. The burned-in captions in these stills are the previous edition's captions, not the narration this
pass reviewed; the pass read the pictures, diagrams, labels and readouts, and the current captions and labels are
checked by the story checks and by the re-rendered stills named under each beat. No narration, source, outline or
markup was given to the viewer pass beyond the listener card and the on-screen labels themselves.

The 2026-12-28 re-renders for the changed/doubtful beats are in
`build/reviews/stills/check-2026-12-28/` (the c2 related-work diagram at 6029/6118/6422/6876, the c3-grid
start/shrink/mid/grow/end at 16328/16693/16748/16777/16917/17100, and the c10-recap update/atlas/weights at
36703/36773/36892/37060); the stills are the current English timeline's standalone frames and were inspected. They
confirm the flags below: the c3-grid 16693 shows the full 8x4x8 grid at the shrink start ("Here the grid shrinks to two probes"),
the midpoint and grow-start (16748/16777) are the shrink's dark 2x2x2 state, while 16917 and 17100 show the 8x4x8 grid
bright; the c2 IBL row fits and the IBL and PROXIES rows are both highlighted at
6422 (the screen-space row at 6876); the c10-recap update readout lands at 36703/36773, with the atlases at 36892 and
the weights at 37060. The selftest with the English timeline now passes 17/17 checks (38 scene beats, no problems;
report in `build/reviews/materials/selftest.json`).

**Two render facts that the stills must not be blamed for** (lab limitations, recorded in `notes.md`):

1. **Standalone frames have no probe history.** A snapshot frame with no video output starts from empty atlases and
   updates the probes once (`gpu.rs:190-211`; `record.rs:256-262,382-383`), so a still's probe lighting and the
   probes' brightness are not the video's accumulated state. The readout can still be waiting ("Reading the probes
   back…") in the c7-backface and c7-bias stills. These are capture artifacts, not story defects; the prose below
   notes them where they occur.
2. **The grid-change beat resets the probes.** In c3-grid the grid shrinks and grows; a standalone still at the
   midpoint catches the reset probes dark. In the video the probes rebuild over the following frames. Extra frames
   for this beat are requested below.

## Per-chapter stills and flags

Flags by kind: (1) cannot tell the main subject, or two compete; (2) an object or mark is there but can't say what
it is; (3) the subject doesn't stand out from what is behind it, is cut off, hidden or too small; (4) a label, number
or formula cannot be read at the size shown; (5) between two stills of the same beat, can't tell what changed.

### Chapter 1 — The paper and its problem

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c1-paper | A title card: the paper's title, four authors, Journal of Computer Graphics Techniques 8(2), 2019. | none |
| c1-bounce | A cut-away room with a bright sunlit patch at the door, a teapot and a blue ball; the red and green walls are lit too. | (2) the blue ball is unexplained and competes with the teapot; fixed in words: "the blue sphere" is now named as a thing the bounced light reaches |
| c1-problem | The same room full of many small spheres of different brightness, with the teapot and the blue ball among them. | (2) the blue ball; (1/2) "each of these spheres is one probe" was ambiguous beside the blue ball; fixed: "small spheres" for the probes |
| c1-solution | Close on one probe (a yellow dot) with a fan of rays ending in points, a grid of coloured cells labelled "Surfel radiance · rays × probes" in the corner, a blue ball and teapot behind. | (2) the inset grid is shown before its reading (its title names it; fully read in c4-surfels); (2) the blue ball (fixed in words) |
| c1-contributions | A card titled Contributions with four rows, each one contribution. | none |
| c1-map | A card of five boxes — Trace, Shade the surfels, Update (Eq. 1), The atlases, Query — linked by arrows, with a dotted next-frame arrow from the atlases back to shading. | none (the boxes are readable; Eq. 1 is a forward label) |
| c1-teach | The room with the blue ball and teapot; the probes appear and fade. | (2) the blue ball (fixed in words) |
| c1-sources | A "Read it in Majercik et al. 2019 JCGT 8(2) · chapter 1" card listing Title, Abstract and Section 1 entries. | (4) the dense card's smallest entry text is at the 24 px floor; readable at 1080p; the card clips its last entry (lab; recorded) |

### Chapter 2 — Related work

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c2-others | A diagram: a Foundations box (four rows, each with a citation), an Other approaches box (five rows), a DDGI box, arrows "built from" and "compared with"; the Other approaches box lit. | (2) the approaches are named only by their rows until the following beats; the diagram is the map, so this is acceptable (the narration names them as it goes). Added 2026-12-24: an IBL row and citations on the other rows; confirmed 2026-12-28 by frame 6029 (all five rows and citations fit inside the boxes; no clipping). |
| c2-proxies | The same diagram with the IBL and PROXIES rows outlined and filled, the other approaches dimmed. | (1) the first sentence is about dense probes / image-based lighting, and no row showed it; fixed 2026-12-24 by adding the "Dense probes: image-based lighting (Martin & Einarsson 2010; Hooker 2016)" row and lighting IBL and PROXIES together. Confirmed 2026-12-28: frame 6422 shows both rows highlighted and the caption "by hand, which bend each lookup and"; frame 6876 shows the screen-space row highlighted; the citations fit on all five rows. |
| c2-screen | The diagram with "Screen-space ray tracing (Valient 2013)" lit. | none |
| c2-voxel | The diagram with "Voxel cone tracing (Crassin et al. 2011)" lit. | none |
| c2-sparse | The diagram with "Precomputed sparse probes (Silvennoinen & Lehtinen 2017)" lit. | none |
| c2-foundations | The diagram with the Foundations box lit, its four rows and citations readable. | none |
| c2-probes | The lit room with many small probe spheres, the blue ball and the teapot; the probe spheres stand out. | (2) the blue ball; fixed by the name and by "small spheres" |
| c2-cage | The blue ball with X, eight probes linked to it with percentage labels, and a readout listing the eight probes' weights and shares; some probes' lines are thick and bright. | (2) the box volumes the sentence names are not drawn; the shares and line thickness show their result (P2); (4) the readout is dense but legible at 1080p |
| c2-leak | The room with its probes (and the blue ball/teapot); the walls are lit; the leak itself is not obvious in one still. | (3) the leaking light is subtle in the midpoint still; the beat's sun sweep and weight switch and the later c7-leak/c7-whole make it; the picture is the right room (animation-dependent) |
| c2-lfp | The room with probes and two insets: an irradiance atlas and a blue distance atlas, the followed tile outlined and linked. | (2) both atlases appear here before their reading; their titles name them (irradiance 8×8, distance 16×16, Rgba16Float), and c6-atlas now reads their colours; the first appearance is early (P2) |
| c2-oct | An orange wireframe octahedron in the room, the blue ball and teapot behind it. | none (the octahedron is the main object and the caption says it folds) |
| c2-cheb | The probe's fan of rays and the surfel-radiance inset; the caption is about variance shadow maps. | (2) the sentence says one texel gathers rays; the texel itself is next beat's subject; the rays are shown (P2) |
| c2-cheb-math | The math canvas: a histogram of ray distances, μ = 1.80 m, σ = 0.53 m, a receiver line at t = 1.90 m, P(d ≥ t) = 0.75, the bound curve and the share curve, and the bound formula below. | none (labels, numbers and formula readable at 1080p; the canvas is the subject) |
| c2-sources | The "Read it in … chapter 2" card with six Section 2 entries. | (4) dense but readable; three further entries (octahedral, chebyshev, cage) are clipped from the card (lab; recorded) |

### Chapter 3 — The probe grid

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c3-grid | A nearly black room with a sunlit patch at the door and a handful of faint specks; no visible grid of probes. | **kept (confirmed by the 2026-12-28 stills 16328/16693/16748/16777/16917/17100): 16693 shows the full 8x4x8 grid at the shrink start ("Here the grid shrinks to two probes"); the midpoint 16748 and grow-start 16777 are the shrink's dark 2x2x2 state; the caption at 16748 is "along each axis, and grows back to eight"; 16328 starts with the 8x4x8 grid (dim) and 16917/17100 show the 8x4x8 grid bright in the lit room.** The grid at the shrink is 2x2x2 probes and the standalone frame has no probe history; the beat's grow (16777-16917) returns to 8x4x8. The contact sheet's midpoint is not the beat's steady state; no story change was made. |
| c3-steps | The lit room with probe spheres, a probe's rays, and the surfel-radiance inset. | none |
| c3-sources | The chapter 3 card with four entries. | none (fits) |

### Chapter 4 — Probe rays

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c4-spiral | Close on a probe (yellow dot) with a burst of rays across the room and the surfel-radiance inset. | (2) the Fibonacci spiral's order is not visible as a spiral; the even spread of rays is; the ray count changes (P2) |
| c4-rotation | The same close probe with a different fan of rays. | (5) one still cannot show the rotation change between frames; the animation carries it; the inset/ray count stay the same (animation-dependent, not a defect) |
| c4-all | The lit room full of probe spheres and their rays. | none |
| c4-surfels | The close probe and rays, the inset with the followed probe's row outlined. | none (the inset's rows/columns and outlined row are visible; the title names it) |
| c4-sources | The chapter 4 card with four entries. | none (fits) |

### Chapter 5 — Shading surfels and blending them in

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c5-shade | The close probe and its rays, the surfel-radiance inset, the teapot and blue ball. | none |
| c5-texel | The update demonstration: the probe with an arrow along one texel's direction, thick and bright rays, the irradiance atlas inset with the texel outlined, and a readout showing the formula, the texel's old value, the rays' weighted mean, α = 0.95 and the new value. | none (readable; the readout is dense but legible) |
| c5-eq1 | The same update view, the readout with α and the formula card; the caption names α. | (4) P2 kept: the readout's row labels truncate with ellipses ("The texel before th...", "This frame's weigh...", "The texel now: (1 ..."); the formula above and the values are readable, and the selftest's readout-fit check passes. Confirmed on the c10-recap update still (the same readout). |
| c5-all | The lit room with probes and both atlases, the followed probe's tiles outlined. | (2) the atlases' reading is in the next chapter; here the insets' titles name them and the narration says "the insets show their texels" (P2, as c2-lfp) |
| c5-hysteresis | A dark room with the teapot; the caption is about low α and flicker. | (3) the flicker and the lag are changes over frames; one dark still cannot show them; the animation carries the beat (animation-dependent) |
| c5-sources | The chapter 5 card with four entries. | none (fits) |

### Chapter 6 — The atlas and the distances

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c6-atlas | The room with probes and both atlas insets: a warm irradiance atlas and a blue distance atlas, the followed tile outlined in both and linked to its probe. | none now: the added sentences say brighter = more light / farther and that the distance view can show mean distance, mean square or spread, brighter where larger |
| c6-oct | The orange wireframe octahedron in the room, the probe's map folding; the blue ball and teapot behind. | none |
| c6-distance | The room with probes and the atlases, the distance atlas showing its blue tiles; the caption is about the miss distance. | none now: the view's channels are explained in c6-atlas; the view switches while the narration names mean/mean square/spread |
| c6-sources | The chapter 6 card with five entries. | none (fits) |

### Chapter 7 — Reading the probes

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c7-leak | The room with the blue ball and teapot, classic probes (probes hidden); the walls are lit; the caption says each probe is weighted by its place alone. | (3) the leak is subtle in one still; the c7-whole contrast (the walls dark with every weight on) carries it; the caption names what is shown (animation-dependent) |
| c7-inputs | The blue ball with X, eight probes linked with percentage labels, and a readout of the weights and X's irradiance. | none |
| c7-backface | The same view; the readout is replaced by "Reading the probes back…". | (2) the missing readout is the standalone-frame artifact (the live video lands it); the probes' lines and percentages show the facing test; not a story defect. A live-frame still is required to confirm the readout lands in this beat. |
| c7-visibility | The view with the readout: several probes show visibility 0.00 and the rest carry the share; X on the blue ball. | none |
| c7-bias | The view with "Reading the probes back…" in place of the readout; X on the blue ball, the test point dot and caption. | (2) the waiting readout (standalone-frame artifact); the small moved dot is visible; a live-frame still is required |
| c7-crush | The view with the readout; the weights' shares and X's irradiance; the caption about the 5% reduction. | none |
| c7-whole | The correctly lit room: the walls dark, the blue ball and teapot lit through the door; the caption lists facing, visibility, then the reduction. | none (the contrast with c7-leak is the point; one still holds the after state) |
| c7-count | The room with too few probes; walls lit (the leak returns). | none |
| c7-sources | The chapter 7 card with six entries. | (4) dense but readable; four further entries (trilinear, epsilon, fig7, count-vs-resolution) are clipped (lab; recorded) |

### Chapter 8 — Bounces

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c8-bounces | The room with the blue ball and teapot, lit through the door; the caption says last frame's probes already held the earlier bounces. | (3/5) one still cannot show the bounce building over frames; the animation carries it (animation-dependent) |
| c8-sources | The chapter 8 card with two entries. | none (fits) |

### Chapter 9 — Experiments on this machine

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c9-methods | The room plus a performance panel: GPU time 1.99 ms, frame time 1180.57 ms (1 fps), a time chart, and the scene and overlay pass times 1.92 ms and 0.05 ms; the caption says classic probes, then DDGI's weights. | (4) the panel's small text is at the readout size and legible at 1080p; the panel's GPU time lists only the scene and overlay passes (lab; the narration claims no trace/update time) |
| c9-reference | The room shown as the reference/DDGI comparison; the caption says this image counts only the four bounces. | (1/3) DDGI and the reference look nearly identical in one still; the wipe animation (here is DDGI's image, here the reference) carries the comparison; a still cannot show the difference (animation-dependent) |
| c9-sources | The chapter 9 card with three entries. | none (fits) |

### Chapter 10 — Conclusion

| Beat | A stranger's one-sentence reading of the still | Flags |
|---|---|---|
| c10-recap | The room with probes and one probe's rays, the surfel inset; the caption says each texel blends in the cosine-weighted mean, keeping α. | (2) the sentence names texels and α but the still shows the rays demo; **fixed 2026-12-24**: the recap now switches to the update demonstration on that sentence (the readout and formula), then the atlases, then the weights. Confirmed 2026-12-28: 36703/36773 show the update demo and readout (Probe 140, texel (2,5), 34 of 64 rays; before/mean/α/now), 36892 the atlases, 37060 the weights. The update readout's row labels truncate with ellipses while the formula and values are readable (P2 kept, see c5-eq1). |
| c10-paper | The room with probes; the caption says the assumption weakens as the probes grow sparser. | none (the grid coarsens in the beat; the caption names it) |
| c10-takeaways | The room with probes; the caption is the second takeaway. | none |
| c10-sources | The chapter 10 card with four entries. | none (fits) |
| c10-references | The references card: 11 works in APA style, the paper in the accent colour. | none (all 11 shown; readable at 24 px) |

## Required flags and what was done

- **c3-grid (kinds 1, 3)**: resolved as kept, not fixed, and confirmed by the 2026-12-28 stills: 16693 shows the full
  8x4x8 grid at the shrink start, 16748/16777 are the shrink's dark 2x2x2 state, the caption at 16748 already says
  "grows back to eight", and 16917/17100 show the 8x4x8 grid bright in the lit room. The dark midpoint is the shrink in progress plus the standalone frame's reset; the
  contact-sheet midpoint is not the beat's steady state.
- **c2-proxies (kind 1)**: the first sentence's subject had no row; fixed by the IBL row + focus.
- **c1-bounce / c1-problem / c2-probes / c7-visibility (kind 2)**: the blue scene object and the probe spheres;
  fixed by naming the blue sphere and the small/probe spheres.
- **c10-recap (kind 2)**: the blend sentence showed the rays; fixed by showing the update demo, confirmed by the
  2026-12-28 stills (36703/36773 update, 36892 atlases, 37060 weights). The update readout's row labels truncate
  with ellipses; the formula and values are readable, and the selftest's readout-fit check passes (P2 kept).
- **c6-atlas / c6-distance (kind 2/4)**: the atlases' colours and the distance views; fixed by the two reading
  sentences.
- **c1-solution, c2-lfp, c2-cheb, c5-all (kind 2, P2)**: early views before their detailed reading; titles name them
  and the reading follows in c4/c6; kept as P2 (the views are the story's data and cannot all be delayed).
- **c2-cage (kind 2, P2)**: the box volumes are named and not drawn; the shares and line thickness show the result.
- **Wait states and dark reset (c7-backface, c7-bias, c3-grid)**: standalone-frame artifacts; live frames are the
  check.

## Result

Every still's description that misses its sentence's subject was either fixed in this pass or is a recorded
capture/lab limitation with a stated check. c3-grid is resolved as kept, confirmed by the 2026-12-28 stills (the
midpoint is inside the shrink; the grow follows; the caption says so). No other kind 1, 2, 3 or 4 flag is left
unfixed or unanswered for the storyboard; kind 5 is answered by motion or is the expected single-still limit of an
animated beat. The only new picture observation is P2 kept: the update readout's row labels truncate with ellipses,
while the formula and values are readable.
