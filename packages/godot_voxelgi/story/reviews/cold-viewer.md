# Cold-viewer review (stills, no narration)

Date: 2026-12-24. Reviewer: the story agent, as a separate pass. Subagent capacity was full (8/8) and
this session could not spawn one, so the agent made the pass itself: it wrote each still's description
from the image before comparing it with the narration, and treated a description that could not name
the sentence's subject as a flag.

Stills: the current English timeline (`build/timelines/en/timeline.json`), 1920 x 1080, with the
captions removed from a copy of the timeline (the frame's own headline, labels, readouts, insets and
source tags are as the video shows them). One still at 15%, 50% and 85% for each animated beat and
two for the others: 193 stills over all 86 beats, plus extra frames at the buffer views and the
changed beats. Contact sheets, labelled with beat id and time: `build/reviews/cold-viewer/sheets/`;
stills: `build/reviews/cold-viewer/stills/` and `build/reviews/cold-viewer/extra/`.

What a stranger sees, chapter by chapter (the beat's headline is on screen and is read as part of the
picture):

- **c1-room**: a room with three coloured walls, an open front and top, a shiny sphere, a teapot, a
  blue box and an orange box; bounces warm the wall side and corners; at 43 s a grid of thin lines
  covers the surfaces. The light change is obvious; the grid lines are low-contrast on the dark floor.
- **c1-map-bake / -sdf / -light / -dynamic / -read / -opaque**: a dark flow chart of nine boxes (Bake,
  Distance field, Light passes, RGBA8 3D texture, Screen pass, Dynamic objects, Opaque pass, Depth
  pre-pass, each with its listing names). The focus moves from box to box, and some boxes carry
  thumbnails of the room or of the light texture. In `c1-map-opaque` the room's thumbnail inside the
  Opaque pass box changes from flat to GI-lit.
- **c1-parts**: a wide shot outside the room; a cyan wire box around it, cells drawn on the surfaces
  (points at the leaves, wire boxes at coarser levels), then the sphere close up with cone circles and
  a small ringed dot labelled "worked cell".
- **c1-gate**: the room and a settings panel whose highlighted rows move; at 13.9 s a cyan wire box
  around the room appears while the caption names a twenty-metre default box; cells fill the room at
  56 s.
- **c1-box**: the room with its cyan box from outside, a readout of the box's numbers, then the room
  covered in cells.
- **c1-recap / c1-sources**: the room covered in cells as a recap; then a source card.
- **c2-map**: the same flow chart, Bake and Distance field highlighted.
- **c2-collect**: the room and box, cut at a height so cells on the walls and floor show; the readout
  names `is_node_voxel_bakeable`, `begin_bake`, `plot_mesh`.
- **c2-cube**: the room in a box that becomes a cube, tall above the room, labelled "the cube, 6.4 m"
  and "128 x 64 x 128 cells of 5 cm"; a code panel steps through `begin_bake`.
- **c2-descent / c2-sat**: the teapot close up with yellow wire boxes stepping down; a label
  "level N, cells N"; in `c2-sat` a red wire box overlaps the yellow one, partly hidden by the teapot,
  and the readout names "separated by edge axis 1" (or 2).
- **c2-all**: the room covered in cells, the octree readout's level counts climbing to 42,289.
- **c2-leaf**: the teapot's leaf as a yellow box with blue sample dots and a readout of the leaf
  (dominant axis, columns hit, alpha); the leaf's records show in `c3-bytes`.
- **c2-material / c2-recap**: cells coloured by their material (albedo view) and then by coverage
  (blue ramp); the readout is hidden.
- **c2-sources**: a source card.
- **c3-map**: the flow chart, Bake and Distance field highlighted.
- **c3-fixup**: cells drawn as balls on the room's surfaces; the worked cell's records readout fills
  with hex and decoded numbers; later the balls turn pink/green/blue (normal view) around a dark cell.
- **c3-parents**: coarser balls and wire boxes; the parent's alpha 0.5 in the readout; code panel.
- **c3-sort**: the sorted-cells bar with eight coloured runs and counts; the room's cells at the
  level being shown.
- **c3-bytes**: the teapot's leaf cells with the records readout; each row's highlight follows the
  narration; the view turns to normals at the end.
- **c3-field**: the room from above with a small "Distance field after N of 3 passes" inset
  (black solid, grey distance, white not reached) and a readout of the worked place; the inset grows
  darker and the readout's passes, distance and byte fill in.
- **c3-upload**: the same room with the distance-field inset, then a "Light texture, mip 0 (128 x 128)"
  inset and later mip 2 (32 x 32), its legend "RGB x dynamic range; checkers have no cell".
- **c3-recap / c3-sources**: cells on the room; a source card.
- **c4-map**: the flow chart, Light passes and 3D texture and Screen pass highlighted.
- **c4-when**: the room with a dotted floor and walls, an orange "omni light" ring that moves; the
  readout gives lights, the 32 limit, dynamic range, brightest leaf, clipped leaves. At 21.8 s and
  37.0 s the omni light is in different places, but the floor's cells under its final position (at the
  sphere's edge) are hidden by the sphere and the floor's dots do not visibly brighten there.
- **c4-direct**: a worked floor cell ringed and labelled "worked cell"; the light vector from the omni
  ring to the cell; a readout of normal, attenuation, shadow march; code panel.
- **c4-shadow**: the worked cell, the omni light and a chain of blue circles marching from the light
  to the cell, growing or shrinking with the distance field; the code's `raymarch` lines light.
- **c4-area**: the room with the ceiling panel as an orange outlined rectangle at the top, the worked
  cell beside the sphere, an orange line from the cell to the panel; the readout's stored RGBA row
  label is cut off ("stored RGBA...").
- **c4-all**: the room covered in cells, each ball showing its direct light (walls and floor in
  colour).
- **c4-write**: the readout's dynamic range and clipped leaves change (2 -> 1, 260 -> 869); cells turn
  white where clipped; then the view switches to the coverage blue ramp; code panel.
- **c4-recap / c4-sources**: the room with cells; a source card.
- **c5-map**: the flow chart, Light passes and 3D texture highlighted.
- **c5-mips**: the room from above; a "Light texture, mip N" inset and the mip readout (propagation,
  children, divisor, parent light, parent alpha); the inset gets coarser and darker with the mip.
- **c5-prop**: the same view; the inset's coarse mip brightens as propagation goes 0.25 -> 1.00.
- **c5-cones**: a floor cell near the red wall ringed as "worked cell"; one cone, then six cones as
  white circles and axes; code panel.
- **c5-march**: the cone's samples as circles from the worked cell; readout of the last cone: on the
  first pass the label was cut to "co..." (`cone 6`), with 11 steps, alpha 0.64, weight 0.15, and the
  "last step" rows showed the first step (1.5 cells) because stopping the march handed `coneSteps`
  back to 0: the six cones were drawn with no steps under the sentence that says they end after eleven
  steps. At the end the camera is close and the last cone's rings are partly hidden by the wall/floor.
- **c5-restore**: the room with the work cell and the light texture slice; the cells brighten after
  the second bounce; code panel.
- **c5-recap / c5-sources**: the room with cells; a source card.
- **c6-map**: the flow chart, Dynamic objects highlighted.
- **c6-mode**: the teapot in its yellow box; the readout's subtitle is cut ("the overlays..."), the
  row "per object,..." is cut; plotted texels appear as balls over the teapot and move with it.
- **c6-views**: the teapot with two insets, "View +x: albedo" and "Lit, shrink map 0" (later +z, or
  map 4); the readout names the view and map.
- **c6-shrink**: the insets shrink (map 1 -> 4 -> 11); the scene shows the teapot, then its plotted
  balls, then coarse wire boxes; at map 11 the lit inset is almost black.
- **c6-mips**: plotted balls at mip 0 and coarse wire boxes at mip 3; the readout's plotted-texel
  count falls.
- **c6-cost**: the teapot covered in balls, then coarse boxes; readout of the teapot's box and the
  per-frame counts.
- **c6-recap / c6-sources**: the teapot with its balls; a source card.
- **c7-map**: the flow chart, Depth pre-pass and Screen pass and 3D texture highlighted.
- **c7-tag**: the sphere with a ringed dot labelled "worked cell"; the readout is titled "A pixel's
  cones ... for the worked pixel", with tag (0, 0xFF), edge fade, cone and reflection rows.
- **c7-space**: the sphere and worked pixel; the readout's cells and edge fade change as the pixel
  moves; the cones are traced.
- **c7-low / c7-high**: the sphere with the four (or six) cones as circles and axes; readout of the
  last cone; the pixel moves round the sphere.
- **c7-spec**: the sphere with one reflection cone that narrows and widens with roughness; readout's
  reflection row is cut to "reflecti...", the colour row to "reflection (rg...".
- **c7-scale**: cones and the worked pixel; readout of the cones; the interior toggle dims the room's
  open side; the readout is unchanged in the two stills around it.
- **c7-quirk**: the sphere with cones and the code panel headed "A pixel's cones / voxel_gi_compute":
  the highlighted lines are the position conversion and the outside test, not a normal-length check;
  the narration is about the normal-length check.
- **c7-recap / c7-sources**: the sphere and cones; a source card (six of eleven entries).
- **c8-map / -bake / -light / -cone**: the flow chart with the relevant boxes highlighted.
- **c8-panel**: the room and the Performance panel: rows `voxelgiComposeCS` 708/723 ms, `scene pass`
  552/613 ms, `voxelgiGiCS` 497/502 ms, `depth pre-pass`, `overlay` (and `composite` later). The
  panel's own subtitle is cut ("The last 120 frames: GPU time (accent), fr...").
- **c8-cache**: the Performance panel with the four light-pass rows (and, in these snapshots, an
  `voxelgiSdfUpload...` row); `voxelgiBounceCS` is the largest of the light rows (40-50 ms) against
  `voxelgiMipmapsCS` 8-10, `voxelgiWriteCS` 5-9, `voxelgiLightCS` 2 ms.
- **c8-sparse**: the room covered in cells with the "What it costs" readout; its subtitle is cut
  ("...counted f..."), and three row labels are cut ("light pass...", "cells, all levels / mip-0 t...",
  "reflection cone steps (roug...").
- **c8-levels**: the same readout with the sorted-cells bar; wire boxes at coarse levels; the pass
  panel with `voxelgiGiCS` highlighted.
- **c8-march**: the room with the omni light, worked cell and circles of the shadow march; the
  near-surface circles are small and the far ones large.
- **c8-cones**: the sphere and cones; the pixel readout's reflection rows cut ("reflecti...",
  "reflection (rg..."); the Performance panel with the light passes.
- **c8-spec**: the sphere and the reflection cone at several roughnesses; readout of the reflection
  cone (label cut).
- **c8-half**: the frame split in two, left "full resolution"; the right title turns "half resolution"
  at the word "on"; the sphere edge gets a ragged edge; the ambient-buffer view shows two grey
  spheres on grey backgrounds; the Performance panel overlays the right side.
- **c8-recap / c8-sources**: cells on the room; a source card (five of nineteen entries).
- **c9-map**: the flow chart, Screen pass and Opaque pass highlighted.
- **c9-mix**: first the ambient buffer (a light-grey room with the walls and objects faintly visible),
  then its alpha, then the lit room; the readout has cut labels "VoxelGI ambi...", "VoxelGI refle...",
  "x enviro..."; the interior toggle removes the sky from the open side.
- **c9-others**: the ambient buffer at first, then the lit room, then the cells drawn over the room at
  half mix while the lighting-debug tag is on.
- **c9-follow**: the sphere with cones, then the teapot with coarse wire boxes and a worked leaf,
  then the floor cell's bounce cones.
- **c9-recap / c9-sources**: the room, then the room with cells; a source card (all six entries).
- **c7-sources, c8-sources and the other source cards**: the card stops partway through the chapter's
  sources; the remaining entries are not on screen (see the ledger).

Flags (each is a still or a pair where a stranger could not name the sentence's subject, or read a
label, or see what changed):

| Id | Beat | Stills | Kind | What the viewer lost |
|---|---|---|---|---|
| V1 | c1-parts, c7-tag, c7-space, c7-low, c7-high, c7-spec, c7-scale, c7-quirk, c7-recap, c8-cones, c8-spec, c9-follow | the pixel demo's ringed dot | 2 | The label says "worked cell" on a dot on the sphere, while the narration calls it a pixel and the readout says "for the worked pixel". |
| V2 | c8-panel | 6.8 s, 22.7 s, 38.7 s (llvmpipe); RTX 4050 still 6.8 s | wrong | The narration says the scene pass "takes most of the frame"; on llvmpipe the panel shows `voxelgiComposeCS` (708-723 ms) above `scene pass` (552-613 ms); on the RTX 4050 it is `scene pass` 5.33 ms above `voxelgiComposeCS` 4.45 ms (49.6% of 10.75 ms, under half). The sentence is false on one device and machine-dependent on the other. |
| V3 | c5-march | 39.2 s (and 23.1 s) | unreadable | The readout row for the last cone is cut to "co..."; the viewer cannot read "cone 6". |
| V4 | c7-tag, c7-space, c7-low, c7-high, c7-spec, c7-scale, c8-cones, c8-spec | most stills (old); RTX stills 54114, 59316 | unreadable | The reflection-cone row was cut to "reflecti..." and the colour row to "reflection (rg...". The first fix shortened the value; the RTX stills showed "reflection ..." still cut, so the value now reads just "{angle}°, {steps} steps" and the label fits. |
| V5 | c9-mix | 7.6 s | unreadable | "VoxelGI ambi...", "VoxelGI refle...", "x enviro..." are cut. |
| V6 | c6-mode, c6-views, c6-shrink, c6-mips, c6-cost, c6-recap | every still | unreadable | The subtitle "the teapot, GI mode Dynamic (the overlays..." and the row "per object,..." are cut. |
| V7 | c8-sparse, c8-levels | 4.7-26.7 s (old); RTX still 66336 | unreadable | "What it costs" subtitle ended "counted f..."; rows "light pass...", "cells, all levels / mip-0 t...", "reflection cone steps (roug..." were cut. The RTX still showed "reflection steps (rough 1 / ..." still cut; the label is now "reflection steps (1/.5/0)" (the 27-character cut still clipped "rough 1/.5/0", so "rough" is dropped; the narration gives roughness). |
| V8 | c4-area | 8.3 s, 46.9 s | unreadable | The row "stored RGBA..." is cut. |
| V9 | c1-gate | 9.9 s | unreadable | The settings subtitle ends "with th...". |
| V10 | c4-when | 21.8 s, 37.0 s (old cue); RTX still 30.3 s | 5, 6 | The floor "under its new position" was hidden by the sphere at the end of the move (old cue ended at x = -0.6 m), so the floor's cells did not visibly brighten where the light ends. |
| V11 | c7-quirk | 6.8 s, 16.9 s | 2, code | The code panel shows `voxel_gi_compute` with the position and outside-test lines highlighted; the normal-length check the narration describes is not in the panel. |
| V12 | c2-sat | 6.9 s, 23.1 s, 39.3 s | 3 | The red rejected child is a thin dashed-looking wire box partly hidden by the teapot; it is easy to miss. |
| V13 | c6-views | 6.2 s, 20.7 s, 35.3 s | 2 | The narration lists albedo, normal, emission and depth; the insets show only albedo and the lit map. |
| V14 | c9-others | 41.6 s | 2 | The narration says Godot's debug view "draws the cells' light as small cubes"; the lab draws fine cells as points. |
| V15 | c8-cache | 8.3 s, 27.6 s, 47.0 s | 2 | The stills show an extra row `voxelgiSdfUpload...` and five light rows, while the narration says four rows appear. |
| V16 | c1-gate | 13.9 s (extra frame 5433) | 2 | The cyan box drawn under "a box twenty metres on each side" is the lab's 6.4 m box; the panel lists both 20 m and 6.4 m. |
| V17 | c1-map-bake, c1-map-light, c1-map-read | all stills | code | The callouts set on these three graph beats are not drawn (lab limitation); the graph highlights the node instead. |
| V18 | c1-sources ... c8-sources | all source cards | cut | The card stops partway through the chapter's source list: c1 5 of 13 after the map beats' entries were added (it showed 6 of 7 before; the new entries' longer descriptions fit fewer per card), c2 5 of 8, c3 5 of 10, c4 5 of 9, c5 5 of 6, c6 5 of 8, c7 6 of 11, c8 5 of 19 (c9 6 of 6 fits). |
| V19 | c8-half | 11.3 s, 37.6 s, 63.9 s | 4 | Both panes are labelled "full resolution" until the word "on" in the sentence; the right pane turns half resolution at that word (a cue-on-word timing, not a loss). |
| V20 | c8-panel, c8-half, c8-cones | performance panel | cut | The panel's own subtitle "The last 120 frames: GPU time (accent), fr..." is cut (shared lab UI). |
| V21 | c1-map-opaque | 4.8 s, 11.9 s | 5 | The VoxelGI change happens inside the ~200 px Opaque-pass thumbnail; the graph highlight does not change. |
| V22 | c1-gate, c1-parts | box outline | — | The box outline is the lab's 6.4 m box; in `c1-parts` and `c1-gate` the camera is close and the outline lies on the room's walls. |
| V23 | c5-march | 36.6 s, 39.2 s (old cue); RTX stills 43467, 43650 | 2, 5 | Under "The last of the six cones ... ends after eleven steps", the six cones were drawn with no steps (stopping the march handed `coneSteps` back to 0) and the readout's "last step" showed the first step (1.5 cells), contradicting "11 steps". |
| V24 | c1-gate, c7-quirk | 5372, 61070 | cut | The top bar cuts a long beat headline ("Forward+ only, on whenever a VoxelGI is in vi...", "A check that is al..."); shared lab UI. |

Adjudication against the narration (what was done):

- V1 fixed: the pixel demo's mark now reads "worked pixel" (`demos-worked_pixel_label`), for all beats
  where the worked pixel is shown; the cell demos keep "worked cell".
- V2 fixed: the sentence "It takes most of the frame." is removed in both editions; the next sentence
  already keeps the screen pass row as the one the chapter is about. The panel's rows are unchanged.
- V3 fixed: the bounce readout has two rows, "cone 6: 11 steps, alpha 0.64" and "weight 0.15".
- V4, V5, V6, V7, V8, V9 fixed by shortening the labels/values (see the text tables): the reflection
  row keeps "reflection cone" with "22.3°, 11 steps" (the narration says half-angle; the RTX stills
  forced a second shortening so the label fits), the colour row becomes "reflection";
  `VoxelGI amb.`, `VoxelGI refl.`, `x env.`; `per frame` and the subtitle "the teapot, GI mode
  Dynamic (CPU overlays)"; the cost labels "only on change", "every frame (measured)", "cells / mip-0
  texels", "reflection steps (1/.5/0)" and the subtitle "an update's work and a frame's,
  counted"; `stored /2.0`; the settings subtitle "the node, its data, and the project".
- V10 fixed: the omni light's move now ends at x = 0.2 m, over the visible floor between the sphere
  and the blue box; still 31295 shows it there, not behind the sphere. (The cells are level-7 dots, so
  the relocation and the readout carry the relight more than the dots' colour; P2 residual, kept.)
- V11 fixed: a `process_gi` listing now shows the normal-length check, highlighted on the words that
  name it; the beat uses it in both editions.
- V12 kept: the red rejected child is drawn where the test rejected it (inside the teapot); the
  teapot's surface hides part of it. It is visible in motion and the readout names the axis. P2.
- V13 kept: the maps switch (albedo / normal / depth) is a pending demonstration control from the
  guide; the insets show the albedo and lit maps and the readout names the view and shrink map. P2.
- V14 kept: the lab's cell view draws fine cells as points; the narration describes Godot's debug
  cubes. The lab's cell view is said to be the lab's in `story/demonstrations.md`. P2.
- V15 kept: a recording with history keeps the bake between frames, so the plan uploads the distance
  field only when the bake changes (`update.rs`, `upload_bake`), and the four light rows appear;
  a standalone snapshot frame uploads the bake first, which adds the `voxelgiSdfUploadCS` row. The
  beat's narration is right for the video. Out of scope (lab recording).
- V16 fixed: the box cue is removed from the twenty-metre sentence; the highlighted `size 20 x 20 x
  20 m` row shows the default, and the lab's own box is drawn in `c1-box` where the narration names
  its size.
- V17 kept: out of scope (lab: `draw_diagram_beat` does not draw callouts). The three callout keys
  (`bake-entry`, `relight-gate`, `process-gi`) are added to chapter 1's `sources`, with `sdf-edt`,
  `dynamic-views` and `gi-buffer-mix` for the other graph beats, so every claim they carry is backed
  by the chapter's reading list and the guide.
- V18 kept: out of scope (lab: `panel.rs:797-801` stops adding entries once the card is full). The
  full lists stay in the chapter headings; the clipped counts are in the ledger; the `c1-sources`
  card now leads with the map beats' entries.
- V19 kept: the right pane turns half resolution at the word "on" (the cue is on that word); the
  labels follow the state.
- V20 kept: out of scope (lab UI).
- V21 kept: the frame-map beat shows the pass in its node's thumbnail; the node is highlighted. P2.
- V22 kept: the box is the lab's; `c1-box` says so on screen and in the readout's `lab box` row. P2.
- V23 fixed (found in the RTX stills of the changed beats; confirmed at 43467 and 43650): the stop cue
  now sets `coneSteps` to 6, so the six cones appear with their six steps during the sentence and the
  readout's "last step" is the last drawn step (14.6 cells), and the next sentence animates 6 -> 11
  (the full eleven steps, ending at 142.7 cells as it runs out of distance). The readout also hides its
  step rows when no step is drawn.
- V24 kept: out of scope (lab top bar); a long headline is cut when the code panel narrows the view. P2.
