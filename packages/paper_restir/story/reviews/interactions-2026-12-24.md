# Interaction review (2026-12-24; per chapter, as built)

A fresh pass over the built investigation. No subagents were available (all eight team slots were held by the story
agents), so this was done as a separate pass over what a viewer gets: the values (`render-lab --package paper_restir
values`), the click handler (`Investigation::click`, `src/paper/restir/mod.rs:146-158`), the actions and images lists
(both empty: no `{run}` action and no published image), the demo definitions (`demos/*.toml`), the README, the
current video stills (the beat stills and the 50 extra stills already rendered) and the package's readouts. The
listener card and outline's claims were used for "what the view meant to show". The interaction kinds available are
those the lab offers: a click on the scene, a dock value (slider/toggle/choice), a value a math score reads, the
Play stage sweeps, comparisons (reference/Experiments), and the free camera; this package defines no inset clicks or
links. No new interaction was built in this validation pass; the rows not built are answered below with reasons, and
the kept rows are in `notes.md` n206–n210.

## What the viewer can change (inventory)

- **Click on the scene**: picks the pixel under the pointer as P (`pickU`, `pickV`), drawn with a P marker and its
  lines in the per-pixel demos (`ris`, `spatial`, `reuse`). The click handler is global; in `room`, `reservoirs`,
  `reference` and `methods` it sets P silently because those demos draw no P (n206).
- **Dock values**: `lightCount` 1..64, `lightPhase` 0..1, `lightIntensity` 0..4; `pickU`, `pickV` 0..1;
  `risStep` 0..64, `risWeigh`, `risPick`, `restirSeed` -1..1000; `spatialStep` 0..16; `biasWeight` 0..2,
  `biasCandidates` 2..20, `biasReveal` 0..5, `biasMark` -1..1, `biasNearZero` 0..1; `toyStep` 0..8, `toyDrop` 0..2;
  `restirCandidates` 1..64, `restirTemporal`, `restirSpatialPasses` 0..4, `restirNeighbours` 1..16,
  `restirRadius` 1..100, `restirVisibilityReuse`, `restirUnbiased`, `restirGeometryTest`, `restirTemporalClamp`
  1..100, `restirView` 0..4, `restirAccumulate`, `restirStage` 0..3, `restirEnvironment` 0..4.
- **Math scores**: the math scenes read the dock where they can: `lightsMath` reads `lightPhase` and `lightIntensity`;
  `paramsMath` uses its fixed example; `toyMath` reads `toyDrop` and `toyStep`; `roundsMath` reads `restirNeighbours`
  and `restirRadius`; `historyMath` reads `restirTemporalClamp`, `restirCandidates`; `biasMath` reads `biasCandidates`,
  `biasWeight`, `biasNearZero`, `biasReveal`, `biasMark`. `weightsMath`, `wrsMath`, `combineMath`, `sourceMath` use
  their example seeds.
- **Experiments**: `experiments/methods.toml` runs streaming RIS, spatial-only biased, spatiotemporal biased and
  unbiased against a 1024-frame streaming-RIS reference (relmse, flip, gpu_ms); the Experiments tab runs it on the
  machine; `--dry-run` lists five runs (reference + four variants).

## Rows, by chapter and view

| View | Interaction | What the viewer does | What it shows (the claim it makes tangible) | Value or handler it needs | Cost | Verdict |
|---|---|---|---|---|---|---|
| `room` (c1, c7, c8) | dock | Changes M, temporal, spatial passes, k, radius, visibility reuse, unbiased, geometry test, clamp, sky, view, stage | The method as the paper runs it; each pass's effect on the same room; the bias/unbiased comparison | restir* values; no click effect (n206) | low | works; P click inert in this view (kept, n206) |
| `lights` (c2-is-math) | dock, play | Moves the example lights' phase and intensity; watches a draw and f(x)/p(x) | Importance sampling: a sample's estimate is what it brings over the chance it was drawn with | lightPhase, lightIntensity | low | works; the example world's 24 lights are the lab's |
| `weights` (c2-ris-math) | play, dock `risWeigh`/`risStep` in the `ris` view | Watches the p-hat/p table, weights, the pick, f(y)/p-hat(y), W and L | w, the pick, W and the light at P | math score; no re-roll of the example | low | works |
| `ris` (c2-ris, c2-wrs, c3-alg3, c3-params) | click P, dock, listing | Clicks P, scrubs `risStep`, sets `risWeigh` 0/1, `risPick`, `restirSeed`, `restirCandidates`; reads the code panel | Cheap candidates by power, the streamed reservoir, W, shading; the code lines lit as the step | pickU/V, risStep, risWeigh, risPick, restirSeed, restirCandidates; click handler | low | works; click P redraws P's candidates and lines (selftest's line check covers the drawn lines) |
| `toy` (c2-toy) | dock, play | Sets `toyDrop` 0/1/2 and `toyStep`; removes the average or the division by p | Every part of W: estimates 4/3, 20/3, 12, average 4; without the average every estimate is 1; without dividing by p the average is 1.5 | toyDrop, toyStep | low | works; the strongest direct cause-effect in the chapter |
| `wrs` (c2-wrs-stream) | play | Watches candidates stream, the record fill, the merge; reads the chance bar against u | WRS's running sum and replacement; two reservoirs merge to 16 | math score (fixed example) | low | works; example seed fixed (n208) |
| `reservoirs` (c2-ris-more, c3-store, c4-rounds-m) | dock, click P | Switches `restirView` 0..4 (lit, light, M, W, visibility), `restirStage` 0..3, candidates, seed | What a reservoir holds: y, M, W; the visibility view; M growing with rounds | restirView, restirStage, restirCandidates, restirSeed | low | works; M/W views now explained by the narration; P click inert in this view (n206) |
| `params` (c3-params-power) | play | Watches the shares become columns, the fill, and one draw (u1 column, u2 part) | The alias table draws by power in two steps | fixed example (n208) | low | works; no value re-rolls the draw (kept, n208) |
| `spatial` (c4-neighbours, c4-test, c6-source) | click P, dock | Clicks P near an edge, sets k, radius, `spatialStep`, geometry test; reads the round's rows | P's neighbours, the geometry test keeping/skipping, p-hat at P times W times M, M and W after the round | pickU/V, restirNeighbours, restirRadius, spatialStep, restirGeometryTest; click handler | low | works; the red skipped neighbours appear with the fixed camera/P (n73) |
| `combine` (c4-combine-math) | play | Watches P's and Q's reservoirs, the factor-by-factor table, the pick and W | The combine weight p-hat_P(y)·W·M; M cancels on P's own reservoir (n210 notes the local w) | math score (fixed example) | low | works |
| `rounds` (c4-rounds-tree, c4-rounds-reach) | dock | Changes k and radius; watches the tree and the reached pixels against k^n | Rounds multiply candidates, k^n M only if neighbours are new; the gain fades | restirNeighbours, restirRadius | low | works; values change the plot and tree |
| `reuse` (c5-temporal, c5-dynamic, c5-visibility) | click P, dock | Clicks P, sets `restirTemporal`, `restirTemporalClamp`, `restirVisibilityReuse`, `restirStage`; reads M/W before and after temporal reuse | The previous frame's reservoir borrowed; the clamp; the shadow ray zeroing W while M stays; the shadow noise without it | pickU/V, restirTemporal, restirTemporalClamp, restirVisibilityReuse, restirStage; click handler | low | works; P now a visible sample (n75) |
| `history` (c5-temporal-math) | dock | Sets `restirTemporalClamp` and `restirCandidates`; reads M over frames | M grows without limit; the clamp to 20×; M_90 = 2880 | restirTemporalClamp, restirCandidates | low | works |
| `bias` (c6-1d, c6-fix) | dock, play | Sets `biasWeight` 0/1/2, `biasCandidates` 2..20, `biasNearZero`, `biasReveal`, `biasMark`; switches the naive 1/abs Z weight to the balance heuristic, the near-zero step on, moves the marker | Why W is half, |Z|/M, the near-zero step's huge weights, the balance heuristic; the marker's readout | biasWeight, biasCandidates, biasNearZero, biasReveal, biasMark | low | works; the marker is a slider, not a click on the plot (n207) |
| `methods` (c7-methods) | dock, performance, Experiments tab | Runs the variants, reads each pass's time in the panel; runs the experiment against the reference | Streaming RIS vs spatial vs spatiotemporal biased vs unbiased; the cost of the new passes; the error against the reference | restir* values, performance panel, Experiments tab (`experiments/methods.toml`) | low | works; the panel's list is full on the RTX recording, partial at one llvmpipe frame (n93) |
| `reference` (c7-reference) | dock | Enables `restirAccumulate`; watches the average settle, and restarts it | Accumulated streaming RIS is an unbiased reference; the SLLN; the restart and settle | restirAccumulate, restirSeed | low | works; settling speed is the machine's (n94) |
| `source` (c6-source-math) | play | Watches Q's and P's bars, Q's sample, p_Q and W_Q | A neighbour's W is built for the neighbour's target, so it is wrong at P | math score (fixed example) | low | works |

## Proposed, not built (with reasons)

| Rank | Proposed interaction | What it would show | Why not built |
|---|---|---|---|
| 1 | Click a neighbour dot in `spatial` to select that neighbour's reservoir and show its sample's p-hat at P, W, M, and its line; click P to return | Why a neighbour's sample counts what it does, one neighbour at a time, and which neighbours the test rejects | The readout already lists the last five combined neighbours with p-hat × W × M and the count; a neighbour pick would need a hit test and state in `spatial.rs`; kept for a future pass, not required for the claim (n206/n207 are the same class) |
| 2 | Click a candidate card in `toy`/`wrs` to highlight its weight and its line of the estimate | The link between one card's weight and its term in W's sum | The cards are already named and lit as they join; a card click would need hit tests on the math canvas; kept |
| 3 | A `paramsSeed` value to re-roll the alias draw and edit the example's 24 shares | The draw's two uniform numbers and the order-independence claim | The scene shows the two numbers and the drawn light; the shares are the example world's; kept (n208) |

## Reach, live data, restraint

- **Reach**: P is labelled and its lines are drawn in the per-pixel demos; the values' help names the per-pixel
  demonstrations. The click has no hint in whole-room demos (n206). The math scenes' values are grouped under
  [bias], [toy], [pick] and [restir]; the marker is a slider (`biasMark`).
- **Live data**: the performance panel updates live (GPU and frame times, pass rows); `reference` accumulates while
  the camera holds still; `methods` runs the current machine's frame; the readouts come from the frame's own data
  (`lab::fetch` / the CPU mirror, selftest).
- **Restraint**: no new controls are proposed for the things the narration already sweeps (candidates, k, n, radius,
  visibility, unbiased, geometry test, clamp, sky, toyDrop, bias weights); the kept proposals would add controls for
  one-neighbour inspection, card inspection, and re-rolling the example, none of which the narration names as a value.

## Ledger rows

Interaction findings are n206 (P click inert in whole-room demos), n207 (bias marker slider only), n208 (fixed
example seeds), n209 (dock controls during math demos), and n210 (the combine table's local w symbol).
