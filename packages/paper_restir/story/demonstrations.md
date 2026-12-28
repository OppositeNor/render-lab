# ReSTIR: demonstrations

Phase 3's record of what the story's structures are, how the lab mirrors them, and how a viewer can explore them
(`new-story`'s `references/demonstrations.md`). The tutorial video uses these demonstrations in every chapter; the
interaction review of 2026-12-24 is in `reviews/interactions-2026-12-24.md`.

## The paper's structures and what the lab shows

| The paper's structure (§, page) | The lab's demonstration and view | What it shows | Resource |
|---|---|---|---|
| Per-pixel candidate stream and reservoir: y, W, M, wsum (§3.1, 148:4–5; §5, 148:10) | `ris` at P (the room, P marked, its candidate lines, `risStep`, `risWeigh`, `risPick`, seed) and `reservoirs` view modes 1–4 (light, M, W, visibility) and stage 0–3 | Candidates drawn by power, their p̂ and p, w = p̂/p, the pick and its weight, W and shading; the reservoir's fields after each pass | `restirCandidates`, `restirSeed`, `risStep`, `risWeigh`, `risPick`, `restirView`, `restirStage`; images `initial`, `visible`, `temporal`, `resA/B`, `prev` |
| The candidate source p: triangles by power, 25% environment map, alias table (Walker 1974) (§5, 148:9) | `room` and `params` math scene (`paramsMath`): the 24 example lights' shares, their alias table's columns and one draw | Why a draw takes two steps and picks a light by power; the lab's spheres use the same kind of table | `lightCount`, `lightPhase`, `lightIntensity`, `restirEnvironment`; `paramsMath` (`alias.rs`, `examples.rs`) |
| Spatial reuse: combine k neighbours' reservoirs, L = 32, n rounds, geometry test (§3.2, 148:5–6; §5, 148:9) | `spatial` at P (`spatialStep`, k, radius, geometry test) and `combine` math scene (`combineMath`); `rounds` math scene (`roundsMath`) | P's neighbours and their samples; kept (yellow) vs skipped (red) neighbours; the combine weight p̂_P(y)·W·M factor by factor; the tree k^n·M and the pixels actually reached | `restirNeighbours`, `restirRadius`, `restirSpatialPasses`, `restirGeometryTest`, `spatialStep`, `restirSeed`; `combineMath`, `roundsMath` |
| Temporal reuse: last frame's reservoir at the reprojected pixel, M clamp 20× (§3.2, 148:6; §5, 148:10) | `reuse` at P and `history` math scene (`historyMath`) | The reservoir before and after temporal reuse, M 32 → 256; visible vs hidden sample; M over frames with and without the clamp; the moving lights | `restirTemporal`, `restirTemporalClamp`, `restirStage`, `restirVisibilityReuse`; `historyMath` |
| Visibility reuse: one shadow ray per pixel before reuse, W ← 0, M kept (Alg. 5 lines 7–9) (§3.2, 148:6) | `reuse` visibility view (restirView 4) and the `spatial` sample lines (yellow visible, red blocked) | Green pixels kept a visible sample, red a hidden one; W = 0 for a hidden sample while M stays; the shadows fill with noise without the test | `restirVisibilityReuse`, `restirView` 4, `restirStage` |
| Bias: W must average 1/p(y) (Eq. 12, §4.1, 148:7); Fig. 7 (p̂ = 2−2x, p₁ = 1, p₂ step), Eq. 19 (abs Z / M), Eq. 20–22, balance heuristic, Talbot O(M²) (§4.2–4.3, 148:7–9) | `bias` math scene (`biasMath`) and its readouts | The true inverse PDF and the mean W; the half-size W past 1/2; the marker's abs Z and 1/p; the near-zero step's noisy W; the balance heuristic; the fix's readout | `biasWeight` 0/1/2, `biasCandidates` 2..20, `biasNearZero`, `biasReveal`, `biasMark`; `biasMath` |
| Unbiased combination: Z = Σ M over sources with p̂(y) > 0, extra shadow ray per neighbour (Alg. 6, §4.4, 148:9) | `room` with `restirUnbiased`; pseudo-code panel (`combine` listing) | The biased and unbiased versions in the room; Alg. 6's Z branch in the code; the edges not darkened | `restirUnbiased`, `restirSpatialPasses`, `restirNeighbours`, code `combine` |
| The paper's comparisons, N = 4 biased / N = 1 unbiased, equal-time error vs a reference (§5–6, 148:10–13) | `methods` with the performance panel, `reference` accumulation, and the experiment `experiments/methods.toml` | Streaming RIS vs spatial-biased vs spatiotemporal-biased vs unbiased; per-pass GPU time; the reference; relmse/flip against it, on the machine that runs it | `restirCandidates`, `restirTemporal`, `restirSpatialPasses`, `restirNeighbours`, `restirUnbiased`, `restirAccumulate`, `restirSeed`; Experiments tab |
| The first camera vertex only, and the limits (§8.1, 148:14) | The room and the scene's surfaces in every demo | The method works on the primary hit; disocclusions, lighting discontinuities, complex geometry and fast lights reduce the gain | the demonstrations above |

## Mirrored as the paper keeps it

- **A reservoir**: `y` (light + point on it, or an environment direction), `W`, `M`; the running `wsum` is internal to
  a pass and W replaces it at the end (§5: "we only store ... y ... M ... W"). The lab's `reservoirs` view modes read
  the same packed words the shaders keep; `restirStage` reads the intermediate images (initial, visible, temporal,
  final) separately, as Alg. 5's stages.
- **The light list and alias table**: the lab packs 64 lights and their power shares and alias columns into the frame
  buffer; the example world's 24 lights in `paramsMath` are the lab's illustration, with its own alias table.
- **The 1D example**: the lab runs the paper's p̂, p₁, p₂ and the same weights through the CPU (`demos/bias.rs`) and
  draws the curves and readouts from those runs; the selftest checks the half-size W and the unbiased weights.
- **The reference**: streaming RIS (no temporal or spatial reuse) accumulated into the running mean; the experiment's
  reference uses 1024 frames.
- **The scene**: the lab's study room with 64 small spherical lights (the paper's scenes are thousands to millions of
  emissive triangles), the lab's GGX-over-Lambert material, and the lab's sky as the environment map (`restirEnvironment`,
  off by default; 25% of candidates when on). The README's "Simplified" list records every difference.

## What a viewer can do (summary; full rows in `reviews/interactions-2026-12-24.md`)

- **Click the scene** to pick P in the per-pixel demos (`ris`, `spatial`, `reuse`), which redraw P's candidates,
  neighbours and shadow ray. Whole-room demos (`room`, `reservoirs`, `reference`, `methods`) draw no P, so the click is
  inert there (kept, n206).
- **Dock values**: light count/phase/intensity; P; RIS steps/weights/seed; spatial k, radius, step, geometry test;
  temporal on/off and clamp; visibility reuse; unbiased form; sky; view mode and stage; the toy's counterfactuals; the
  1D example's candidates, weight, near-zero step, reveal and marker; the reference accumulation.
- **Play/math scenes**: each math beat sweeps the score stage by stage (the clips in `package_restir_script`); the
  viewer can replay the scene and set the dock values the score reads (`toyDrop`, `biasWeight`, etc.).
- **Experiments**: `experiments/methods.toml` (five runs; relmse, flip, gpu_ms) from the Experiments tab; the
  performance panel's live pass times.
- **Free camera** and the standard viewer controls (orbit, pan, fly, dock tabs, inspector/graph) are the lab's.

## Done when

- Every structure in the outline has its storage recorded above and mirrored by a view (the reservoir fields, the
  alias table, the screen-space neighbourhood, the 1D example, the reference).
- Every view has its interaction considered in `reviews/interactions-2026-12-24.md`; every taught topic has its
  demonstration (RIS in `ris`/`weights`, WRS in `wrs`, combine in `spatial`/`combine`, temporal in `reuse`/`history`,
  visibility in `reuse`, bias in `bias`, unbiased in `room`/`combine`'s listing, comparisons in `methods`/`reference`).
- Every proposed interaction not built is answered with a reason (the interaction review's "Proposed, not built").
- The pick round trip is covered by the selftest's checks: P's candidates recomputed by `cpu.rs` from the same
  inputs; the demonstration lines checked visible/blocked where drawn; the GPU reservoirs checked against the CPU
  mirror (see the guide's selftest record).
