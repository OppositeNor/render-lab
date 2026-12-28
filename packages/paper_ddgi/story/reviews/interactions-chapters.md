# DDGI: interaction review, per chapter of the built storyboard (Phase 7, 2026-12-24)

A fresh pass over the views, values and handlers of the ten-chapter storyboard as built. The views, their stills
(`build/reviews/stills/`), `render-lab --package paper_ddgi values`, `actions`, `images` and `clips` were read; the
Phase 3 interaction review (`story/reviews/interactions.md`) is kept as written; its three "Open (Phase 6)" items are
reconciled in the ledger. No subagent was available at this delegation depth; the pass is separate from the builders.

**What the viewer can do, globally.** Clicking the scene picks a probe sphere when the probes are shown, else the
surface point under the cursor as X and its normal (`Investigation::click`, `src/paper/ddgi/mod.rs:146-158`; the
cut-away walls still stop rays but not clicks). The dock exposes: X and its normal; the followed probe and the texel
of its irradiance map; the octahedral unfold; the distance view (mean, mean square, σ); the Chebyshev receiver t;
the grid counts; rays per probe; hysteresis; the distance lobe exponent; update on/off; the bounce link; the four
query weights and the bias; direct/indirect show; probe spheres and radius; the sun's azimuth, elevation and
intensity; the reference switch; the cut-away walls; the ray seed; the baked sun; and the teapot's and sphere's
positions. `actions` and published `images` are empty; the atlas and ray insets are drawn by the demos
(`demos/atlas.rs`, `demos/rays.rs`), and the Chebyshev canvas has the five clips (`clips`).

## Per chapter

| Chapter | Views | What the viewer can try | Works | Missing or to improve |
|---|---|---|---|---|
| 1. The paper and its problem | title card, contributions, map diagrams; `room`, `probes`, `rays`; sources card | click a probe sphere or the surface; move the sun; probe radius; turn indirect light on/off; rays per probe; seed | the probe click picks the sphere; the sun sweep shows direct vs indirect; the ray count changes the fan | the map/contributions are cards, not interactive (right for an introduction) |
| 2. Related work | related-work diagram; `probes`, `weights`, `rays`, `atlas`, `octahedral`; Chebyshev math canvas | click a probe or a surface point X; move X through its cell; toggle backface/visibility/crush; bias; distance view; unfold the octahedron; drag the receiver t; sweep rays per probe | the X drag (dock `ddgiPoint*`) changes the eight shares live; the weight toggles change the room; the unfold slider goes sphere → octahedron → square; the receiver t moves the marker and readout; the Chebyshev math canvas works within its script budget | the trilinear weights are shown as shares and line thickness, not as the opposite-corner boxes the narration names (P2); the atlas insets are not clickable (P2); the octahedron's pole is world +z, so the square faces the default camera (fine) |
| 3. The probe grid | `probes`; `rays`; sources card | grid count sliders; probe click; rays per probe | the grid shrink/grow changes the probe count and the space; a click picks a probe | the grid change resets the live probes (the room darkens and brightens over the following frames); the beat's midpoint still catches the dark moment — the capture limitation is noted in the cold-viewer review |
| 4. Probe rays | `rays`; sources card | probe click; rays per probe; seed (fixed or new per frame); camera | the ray fan, the surfel radiance image (rays × probes) and the followed row outline show the same probe; the seed fixes or changes the rotation | the Fibonacci spiral's order is not shown as a direction plot; the even spread is visible (P2); the surfel discs are points, not sized in metres (P2) |
| 5. Shading surfels and blending them in | `rays`, `update`, `atlas`, `room`; sources card | texel sliders; hysteresis; probe click; sun; ray count; bounce link | the update readout works Eq. 1 on the chosen texel (before derived from Eq. 1, mean, α, now); the hysteresis sweep changes the lag and flicker; the atlas shows every texel updating | none essential; the "before" is derived (labelled) |
| 6. The atlas and the distances | `atlas`, `octahedral`; sources card | probe click; distance view; unfold; lobe exponent; rays per probe; grid; sun | the resolved/distance atlas tiles, the followed tile and its gutters; the distance view switches mean / mean square / σ; the lobe exponent changes the distance tiles | the atlas tiles are not clickable to pick a probe or texel (P2); a viewer cannot see the longest distance kept (`ddgiMaxDistance`) directly, only the miss-ray behaviour; the distance view's channels are now read in the c6-atlas narration |
| 7. Reading the probes | `room`, `weights`; sources card | click a surface X; move X; weight toggles; bias; distance view; grid; sun; probes on/off | the eight cage probes, their shares (lines, labels, readout) and the factors; the weight toggles produce the Fig. 7 progression; the bias slider moves the test point; the sphere's hidden probes show visibility 0 | the readout in the snapshot still waits ("reading the probes back…") — a standalone-frame artifact; the live view lands; the box volumes are not drawn (P2); the atlas insets are not clickable (P2) |
| 8. Bounces | `bounces`; sources card | bounce link on/off; sun; probes; camera | the link on/off changes how many bounces the probes hold; the room fills over frames | the bounce's effect is slow and subtle in a still; the animation carries it (the cold-viewer note) |
| 9. Experiments on this machine | `room` + performance panel; `reference`; sources card | sun; rays per probe; grid; weights; reference switch; the experiments file (`experiments/weights.toml`) runs the comparisons | the performance panel times the frame and the scene/overlay passes live; the reference cross-fades; the experiments file rebuilds the paper's comparisons | the panel's GPU passes are the scene and overlay; the DDGI program dispatches are not listed (the narration claims nothing about trace/update times; lab limitation); the reference's first frames are noisy (the recording warms up; the live view averages) |
| 10. Conclusion | `rays`, `atlas`, `weights`, `room`; sources and references cards | all of the above; the recap replays the demonstrations | the recap switches to the rays, update, atlas and weights views as each step is named; the references card lists all 11 works | none new; the c10-recap now shows the update demo while the blend step is said |

## Ranked recommendations

| View | Interaction | What the viewer does | What it shows (the claim it makes tangible) | Value or handler it needs | Cost | Status |
|---|---|---|---|---|---|---|
| `atlas` / `update` insets | click a tile or texel in either atlas | click the atlas inset | picks that probe and texel in the scene, the readout and the other atlas; shows the texel's direction from the probe | an inset click handler (the inset is a `PictureInset` built in `demos/atlas.rs`; the current scene click picks a probe sphere or X, not a tile) | moderate: a handler, a pick round-trip in the selftest, stills | open P2 (the dock's `ddgiProbe`/`ddgiTexelX/Y` already let a viewer pick; the Phase 3 review listed this as an open item) |
| `weights` / `probes` (c2-cage) | draw the opposite-corner box volumes at X | move X in its cell | the trilinear weight as the volume share of the box; the eight boxes sum to the cell | a box overlay in `demos/weights.rs` (the readout already gives the shares) | moderate: one overlay and a still | open P2 (the narration names the boxes; the shares and lines show their result) |
| `rays` | size the surfel discs in metres | zoom the probe camera | how far each surfel is, as a disc whose size is its world size | a disc radius from the camera distance (`demos/rays.rs` draws points) | small | open P2 (Phase 3 open item) |
| `reference` | show the sample count or warm up the stills | hold still, watch the reference settle | the reference's convergence while nothing moves | the averaged-frame count in the readout | small | kept P2: the recording warms up the reference; the live view averages; the short stills are noisy (Phase 3 open item) |
| `room` (c2-leak, c7-leak, c7-whole, c8-bounces) | a clear before/after toggle for the leak and the bounce | toggle the weights or the bounce link | the leak and the extra bounces, as a comparison at one camera | the existing toggles; the narration already toggles them | small: a hold on the before state in the storyboard | kept: the story's toggles and the c7-leak → c7-whole contrast carry it; the stills alone are subtle (cold-viewer note) |

## Reconciliation of the Phase 3 review's open items

- **Atlas image click handler:** not built; recorded as an open P2 above. The Phase 3 review's item is still open.
- **Surfel discs sized in metres:** not built; recorded as an open P2 above.
- **Reference noise in short stills:** kept; the recording warms up, the live view averages; recorded above.
- The `divergence` demo is removed (2026-12-09), so the Phase 3 table's row for it is dropped from the current review.
- The Phase 3 review's "works" verdicts were re-checked against the current build and still hold.

No interaction gap is a P0 or P1: every beat has a view a viewer can stop, change or replay (the dock and the
clicks cover the subjects), and the missing items are richness, not reachability.
