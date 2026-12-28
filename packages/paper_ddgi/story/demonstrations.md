# DDGI: demonstrations

Phase 3 (`new-story`, `references/demonstrations.md`; `new-story-paper`, "Demonstrations of a paper's method"). Each
structure as the paper defines it, the picture that explains it, the transition
between them, the subject, and the interactions. Status: designed; built in Phase 3's build step with the package
(Phase 4's port), then the interaction review.

## 1–2. The structures, as the source keeps them, mirrored

| Structure | The paper | The lab's view (separate views as the source separates them) |
|---|---|---|
| Probe grid | vertices of an axis-uniform grid, power-of-two counts, per-axis spacing (p8) | spheres at the probe positions, each shaded by its own irradiance map in the direction of the view normal; the picked probe ringed |
| Probe rays / surfels | n rays per probe, rotated Fibonacci; up to n·m surfels with position and normal (p8–9) | **two views**: the ray image (rays × probes, one row per probe, the picked probe's row outlined), decoded as hit distance or radiance; in the scene, the picked probe's rays as lines ending in surfel discs coloured by radiance |
| Irradiance atlas | 8×8 octahedral per probe, one atlas, one-pixel gutters (p6, Fig. 3) | the atlas inset, titled "irradiance · 8×8 per probe · Rgba16Float", the picked probe's tile outlined, gutters drawn darker |
| Distance atlas | distance and distance², 16×16, RG16F (p6) | a second inset, "distance, distance² · 16×16 · Rgba16Float", the **same probe outlined**; channel choice: mean distance / mean square / σ² decoded |
| One probe's maps | spherical distributions (p6) | the picked probe's irradiance and distance as a sphere around it in the scene (direction → texel), morphing to the flat tile (octahedral unfold) and back |
| Eq. 1 on a texel | texel direction, rays' cosine weights, blend at 1 − α (p10) | the picked texel's direction as an arrow from the probe; each ray's weight as its line's thickness and a bar chart; readout: old, mean, new |
| Query at a point | 8-probe cage, weights per probe (p13–14, Fig. 6) | the picked point (click on the scene), its cage's eight probes linked to it by lines whose thickness is the probe's share; readout rows split each weight into backface × visibility × trilinear → share, and give the irradiance at X (with the low-irradiance reduction); the biased test point drawn |

## 3. The pictures (references: the paper's Figs. 3, 6, 7, 9; Cigolle Fig. of the octahedral unfold; VSM's Chebyshev curve)

- **Leak**: Fig. 7 redrawn live: the closed room, the camera in the back corner, light entering only by the door.
  Classic probes light the back walls; each weight switched on removes part of it.
- **Irradiance on a sphere**: a probe as a small sphere whose colour in each direction is its irradiance (the classic
  probe debug view) — then cut open as its octahedral tile.
- **Octahedral fold**: a sphere flattened onto the octahedron |x|+|y|+|z| = 1, the lower half folded out over the
  diagonals into the square; one direction followed as a dot onto its texel (math canvas or 3D morph via a value).
- **Chebyshev**: on the math canvas, one texel's distance samples as a histogram, its mean and σ marked, the bound
  σ²/(σ² + (t − μ)²) plotted against the receiver distance t, the receiver dragged along t (render_lab_math).
- **Lobes**: the cosine lobe and the cosine-power lobe (power 1 → 32) drawn as surfaces around the texel's direction.
- **Weights**: Fig. 6 in 3D on the teapot: the point, its normal, the view vector, the bias offset, the eight probes.

## 4. Transitions

The atlas inset ↔ the probe's sphere (a `ddgiUnfold` value 0 → 1 morphs sphere → octahedron → tile); the room ↔ the
math canvas for Chebyshev (a cut on a 2D beat, returning to the same probe); the full grid → one probe (the probes
shown, the followed one ringed: `ddgiShowProbes`, `ddgiProbe`).

## 5. Subject

The teapot on the room's floor, in the light from the door: its curved surface reads the eight weights best (a wall
would give every point the same cage). The closed room is the leak's subject (Fig. 7's setup). One probe near the
teapot is the worked probe throughout (its rays, its texel, its tile); one point on the teapot's lid is the worked
shading point.

## 6. Interactions (values a story can set too)

- Click a probe sphere: pick it (`ddgiProbe`), outlined in both atlases and the ray image; its rays and sphere shown.
- Click an atlas texel (either inset): **not built** (open P2 in `notes.md`); the dock's `ddgiProbe` and `ddgiTexelX/Y` pick the
  probe and texel, and Eq. 1's readout and the texel's arrow follow them.
- Click the scene on a surface: pick the shading point (`ddgiPoint`); its cage, weights, and test point drawn.
- Dock: weights (`ddgiBackface`, `ddgiVisibility`, `ddgiCrush` toggles; `ddgiBias` slider), `ddgiRays`,
  `ddgiHysteresis`, `ddgiDepthSharpness`, the grid counts (`ddgiGridX/Y/Z`), `ddgiMultiBounce`, `ddgiUpdate` (updates
  on/off), the cut-away walls (`ddgiWalls`), the sun's angle, the teapot's and sphere's positions.
- Comparison: classic probes vs DDGI (the room and weights demos), DDGI vs the path-traced reference (`ddgiReference`);
  `experiments/weights.toml` measures the variants against the reference.

## 7. Taught topics → demonstrations

| Topic | Demonstration | Worked example (step values) | Sweep |
|---|---|---|
| irradiance probes | `probes` | one probe, then the cage at a point moved through the cell | the point's position (trilinear weights) |
| why probes leak | `probes` | the probe behind the wall lighting the back floor | classic ↔ visibility |
| octahedral maps | `octahedral` | one direction onto its texel (`ddgiUnfold`) | direction dragged |
| Chebyshev test | `chebyshev` (math) | one texel: samples → μ, σ² → bound at three t | t dragged |

## 8–10. Build, review, gate

To do with the package: the views and clicks, the pick round-trip in the selftest, stills of each view, then the
interaction review (`story/reviews/interactions.md`), then the gate.
