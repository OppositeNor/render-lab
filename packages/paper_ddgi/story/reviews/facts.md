# DDGI: fact check (2026-12-24, fresh pass after the 2026-12-09 revision)

## The edition and the method

- **Paper.** Zander Majercik, Jean-Philippe Guertin, Derek Nowrouzezahrai, and Morgan McGuire, *Dynamic Diffuse Global
  Illumination with Ray-Traced Irradiance Fields*, Journal of Computer Graphics Techniques 8(2), 2019, pp. 1–30,
  http://jcgt.org/published/0008/02/01/ (p30). The PDF read is the recorded edition, SHA-256
  `d5e27ff2eb43ab197127f2911f1fac49e475274e1effed9d9a28a4ed8eab411d` (30 pages, created 2019-06-03); printed page *n*
  is PDF page *n*. The article's licence is CC BY-ND 3.0 (p30): no figure is reproduced in the package.
- **Lab code.** `packages/paper_ddgi/src/paper/ddgi/` and `shaders/` at the working tree (HEAD `c081379` plus the
  validation edits of this session), and the package's `README.md` "Simplified" list, `scenes/ddgi-room.toml`, and
  `demos/`, `experiments/weights.toml`.
- **No authors' code.** The authors' code has no licence and is refused: it was not read, used, or cited for this
  check. Every claim is checked against the paper's text and the lab's own code alone. This replaces the 2026-12-06
  fact check (its record was deleted on 2026-12-09; it was recovered from git history only to see what it had covered).
- **Scope.** All 233 sentences of the current ten-chapter English storyboard (and their Chinese paragraphs), with
  special attention to every claim added or changed after the 2026-12-06 check and to claims the 2026-12-09 revision
  changed when the authors' code was removed. The 2026-12-06 pass had verified the unchanged claims against the paper
  and the authors' code; where the old evidence was the authors' code, the claim is re-checked here against the paper's
  text and the lab's own code, without it.

**Classes.** *Stated*: the paper's text says it (cited by section, page and equation/figure). *Derived*: follows by
standard mathematics from what the paper states or from the lab's declared construction. *Lab's*: a choice of the lab
where the paper gives no formula or value, said as the lab's (`README.md`, "Simplified"; `research.md`, §4–5).

**Result.** Every changed or added claim is verified as stated, derived, or the lab's. Two precision corrections and
one purpose clause were made; no unverified fact remains. The limitations recorded at the end are known lab/design
choices, not unverified claims.

## Claims added or changed since the 2026-12-06 check

The 2026-12-09 revision removed the Divergence chapter and every claim that rested on the authors' code. These are the
claims that changed, checked now against the paper and the lab.

| Beat | Claim as heard | Class | Evidence | Verdict |
|---|---|---|---|---|
| c1-contributions | "Four of the paper's contributions make up the method this video follows": dynamic occlusion-aware probes with a compact GPU layout; probe rays independent of the screen's resolution; a robust interpolation; an evaluation against path tracing | Stated | p4 §1 lists five contributions: bullets 1–4 are those four; bullet 5 is open-source reference shaders, which the video does not follow. The diagram has four rows; the fourth is the evaluation (p4: "Evaluation of a system for producing results nearly identical to (offline) path tracing"). | verified |
| c1-teach | "The lab implements the method from the paper's text alone." / "Where the text gives no formula or value, the lab makes its own choice, and the video says so." | Lab's | No authors' code is used; `README.md` "Simplified" lists the choices; `research.md` §1, §4–5; `source-index.json` cites the paper only. | verified |
| c2-cheb-math | "The paper biases the test by the mean and the variance, as variance shadow maps do, so a receiver near the mean is not hidden." | Stated + Derived | p14 §5.2: "we apply mean- and variance-biased Chebyshev interpolants, as detailed in the variance shadow-mapping method"; the effect follows from the mean/variance bias and is the lab's implementation (`ddgi_shading.wgsl:267-277`: mean shifted by +0.02 m; variance floored at 1e-4 m²). | verified (purpose clause added 2026-12-24; see corrections) |
| c2-cheb-math | "It gives no values, so the lab picks small ones of its own." | Stated + Lab's | The text gives no bias values (p14) and defers exact details to its reference implementation (p11), which is not used. Lab: `cpu.rs:299-300` `MEAN_BIAS = 0.02`, `MIN_VARIANCE = 1e-4`; `ddgi_shading.wgsl:259-262`; `README.md` "Simplified". | verified |
| c4-spiral | "The spiral steps evenly in height from the top of the sphere to the bottom, and turns by the golden angle at each step." | Derived (standard construction) | p9 §4.2 states the pattern by name: a "stochastically-rotated Fibonacci spiral pattern, similar to [McGuire et al. 2017b]"; it does not spell out the construction. The standard spherical Fibonacci point set is `cos θ = 1 − (2i+1)/n`, `φ = 2π·frac(i(Φ−1))`; the lab implements it in `ddgi_shading.wgsl:231-238` and `cpu.rs:152-160`. The narration describes the spiral, not the paper's words. | verified (derived/reference; recorded below) |
| c4-rotation | "The paper rotates the spiral at random." | Stated | p9 §4.2: "stochastically-rotated Fibonacci spiral pattern". | verified |
| c4-rotation | "In the lab, each frame turns the whole spiral by one random rotation, the same for every probe." | Lab's | `gpu.rs:204-205` one `cpu::rotation(seed(state, frame))` per frame; `ddgi_passes.wgsl:39-41` all probes use the same `ddgiRotation()`; `cpu.rs:163-176` uniform random rotation. The paper specifies the stochastic rotation, not a per-frame shared one. | verified |
| c5-texel | "Each ray counts toward that texel by the cosine between its direction and the texel's, and rays that face away count for nothing." | Stated | p10 Eq. 1: `max(0, texelDir · rayDir)`. Lab: `ddgi_passes.wgsl:133`; `cpu.rs:221`. | verified |
| c5-texel | "Eq. 1 as printed only sums them, so the lab divides by the weights' sum." | Stated + Lab's | p10 Eq. 1 prints `lerp(old, Σ max(0, texelDir·rayDir)·rayRadiance, hysteresis)` with no division. Lab divides by Σw: `ddgi_passes.wgsl:131-146`; `cpu.rs:215-226`. | verified |
| c5-texel | "The rays' radiance averaged with those weights gives the texel's mean for this frame." / "The cosine weights over a hemisphere total pi. So that mean, times pi, is the irradiance of a surface facing the texel's way." | Derived + Lab's | The texel holds the cosine-weighted mean radiance (E/π): `ddgi_passes.wgsl:106-110`; `ddgi_shading.wgsl:333-334` multiplies the weighted mean by π at the query. ∫_hemisphere cos θ dω = π, so E = π·mean; `README.md` "Simplified". The paper prints the raw sum without the π; the lab's conversion is stated as the lab's. | verified (π sentence added 2026-12-24; see corrections) |
| c5-eq1 | "The texel then blends that mean into what it held. It keeps a fraction alpha of its old value, and takes one minus alpha of the new mean." / "The paper calls alpha the hysteresis, and uses values from 0.85 to 0.98." | Stated (text) + Lab's (formula as run) | p10: "alpha-blending in the new shading results at a rate of 1 − α, where α is a hysteresis parameter … We set α between 0.85 and 0.98." The printed Eq. 1's `lerp(old, sum, hysteresis)` would put α on the new term, which contradicts the sentence just above it; the lab follows the text and its formula is labelled "Written as the lab runs it": `ddgi_passes.wgsl:142-146` (`mix(sum/weights, old, alpha)`), `cpu.rs`; `README.md` "Simplified". | verified; the printed lerp's argument order is a recorded reading (below) |
| c5-eq1 | "On a probe's very first frame, the lab sets alpha to zero, so each texel takes its first rays whole." | Lab's | `gpu.rs:204` first frame; `ddgi_passes.wgsl:117-119` α = 0 when the first-frame word is set; `ddgi_passes.wgsl:142-146`. The paper does not state this. | verified |
| c6-distance | "The paper gives no power, and the lab uses thirty-two." | Stated + Lab's | p10–11: distances are sharpened "according to a cosine-power lobe distribution", with no exponent given. Lab: `ddgi_shading.wgsl:32-34` default 32 (range 1–100); `ddgi_passes.wgsl:166`; `README.md` "Simplified". | verified |
| c6-distance | "Rays weighted below one thousandth are left out of a distance texel." | Stated | p11: "We do not update texels weighted below a threshold (we used 0.001) in the cosine-power lobe distribution." Lab: `ddgi_passes.wgsl:166-168`; `cpu.rs:230-247`. | verified |
| c6-distance | "In the lab, a ray that leaves the room counts as the longest distance kept, a length that grows with the spacing of the probes." | Lab's | The paper gives no miss distance. Lab: `ddgi_shading.wgsl:127-131` `ddgiMaxDistance = 1.5 · length(ddgiStep())`; `ddgi_passes.wgsl:161,169` a miss or farther hit counts as `far`; `README.md` "Simplified". | verified |
| c7-backface | "The paper gives no formula, so the lab uses the cosine between them, cut off at zero." / "So a probe level with the surface, or behind it, gets no weight." | Stated + Lab's | p13 §5.2: a soft threshold "falls off smoothly as the dot product of the shading normal with the direction towards a probe approaches zero"; no formula. Lab: `ddgi_shading.wgsl:309-315` `max(0, dot(n, normalize(P−X)))`; `cpu.rs:367-372`. | verified |
| c7-visibility | "The lab's small biases, from the second chapter, keep a probe from hiding a point that sits near its mean." | Lab's (corrected) | `ddgi_shading.wgsl:267-277`: variance floored at 1e-4 m², mean shifted by +0.02 m, so `dist ≤ mean + 0.02` returns 1; `cpu.rs:297-322`. The paper asks for mean- and variance-biased interpolants (p14) and gives no values. | verified after correction: "right at its mean" → "near its mean" (the bias shifts the boundary; a point exactly at the raw mean is already visible without it) |
| c7-bias | "So the test point moves off the surface by half the normal plus half the direction to the viewer. The lab scales that by a fifth of a metre." | Lab's | `ddgi_shading.wgsl:303-305`: `v = X − P + (n + wo)·(0.5·bias)`, `bias` default 0.2 m (`ddgi_shading.wgsl:47-49`); `cpu.rs:360`; `demos/weights.rs` draws the test point; `README.md` "Simplified". The paper gives a bias proportional to the normal and the direction, with no formula or value. | verified |
| c7-bias | "The paper's text moves it toward the probes, but its figure moves it toward the viewer, and the lab follows the figure." | Stated (text vs figure) + Lab's | Text p14: "a bias proportional to the shading normal and the direction to the probes"; Fig. 6 caption p13: "we offset from the world-space position at X based on the surface normal and the camera-view vector". Lab: `wo` toward the viewer (camera, or probe for a surfel) in `ddgi_shading.wgsl:303-305` and `ddgi_passes.wgsl:99`. | verified |
| c7-crush | "The paper then reduces very low irradiance, below five percent of the range, because the eye notices faint light in dark places." | Stated | p14: "a perceptually-based weighting … to account for the human visual system's sensitivity to (relatively) low-intensity lighting in otherwise dark regions (i.e., light leaks): we reduce the contribution of very low-irradiance values (i.e., less than 5% of the representable intensity range) according to a monotonically-decreasing curve profile". Scaling the value is equivalent to scaling its contribution in the weighted sum. | verified |
| c7-crush | "It names no curve, so the lab picks one." / "A probe's irradiance below five percent of what the screen shows as white is scaled by its share of that five percent." | Stated + Lab's | The paper names no curve. Lab: `ddgi_shading.wgsl:279-287` `e·(luminance/0.05)` when luminance < 0.05; `cpu.rs:325-330`; `README.md` "Simplified". | verified |
| c7-crush | "Last, the trilinear weight multiplies in, and the eight weights are divided by their sum." | Stated | p14 bullet 5: "standard trilinear interpolation based on the distance between the shading point and the probe centers, using the aforementioned weighting and biasing factors"; p15: "when normalizing the weights". Lab: `ddgi_shading.wgsl:324,334`. | verified |
| c7-whole | "Facing comes first, then visibility, then the reduction of low irradiance." | Lab's order, not the paper's | The narration says "the lab switches the weights on one by one" (`c7-whole`). The paper's bullets list backface, low irradiance, Chebyshev, bias, trilinear (p13–14); Fig. 7 shows backface, visibility, bias. The lab's toggling order is its own; no paper order is claimed. | verified |
| c9-methods, c9-reference, c10-* | Renumbered from old c10–c11; no narration claim changed except the map's removal of the square-root blend from the weights' list | — | The old Divergence/energy/sqrt claims are gone: `git grep` finds no "reference code", "square-root", "cube the bound" or code-entry keys in the published package. The remaining claims in these chapters are unchanged and were verified in the 2026-12-06 pass; re-read at p15, p19, p25–26. | verified |

## Claims added in this validation pass (2026-12-24)

| Beat | Claim | Class | Evidence | Verdict |
|---|---|---|---|---|
| c1-bounce | the bounced light reaches "the blue sphere" | Lab's | `scenes/ddgi-room.toml:89-102`: the sphere object, albedo [0.25, 0.4, 0.82], at (−1.5, 0.45, −1.3); lit by indirect light in the still. | verified |
| c1-problem, c2-probes | "small spheres" / "probe spheres" are the probes | Lab's | Probe radius 0.07–0.1 m (`ddgiProbeRadius`, `ddgi_shading.wgsl:63-65`); the scene's blue sphere is radius 0.45 m (`scenes/ddgi-room.toml:98-106`). | verified |
| c6-atlas | "In the irradiance atlas, brighter texels mean more light, and in the distance atlas they mean farther." | Lab's | `demos/atlas.rs:103-124` `colour()`: irradiance is tone-mapped radiance; distance mode 0 is `texel.x / far`, so brighter is farther. The inset titles name the data and format (`text/en.ftl:129-130`). | verified |
| c6-atlas | "The distance view can show the mean distance, the mean square, or the spread, brighter where the value is larger." | Lab's | `demos/atlas.rs:110-116`: modes 0 mean/far, 1 mean square/far², 2 √(E[d²]−μ²)/(0.25·far); each is monotone in the named quantity. `help-ddgiDistanceShow` (`text/en.ftl:152`) names the three. | verified |
| c2-cheb-math | "so a receiver near the mean is not hidden" | Derived + Lab's | As c7-visibility: mean bias +0.02 m and variance floor 1e-4 m² (`ddgi_shading.wgsl:267-277`); the paper asks for the bias (p14) and gives no values. | verified |
| c5-texel | "The cosine weights over a hemisphere total pi." | Derived | ∫_hemisphere cos θ dω = π; the lab's `ddgi_shading.wgsl:333-334` multiplies the weighted mean by π to get irradiance. | verified |
| related work diagram | dense probes / image-based lighting (Martin & Einarsson 2010; Hooker 2016), proxies (Lagarde & Zanuttini 2012), screen-space ray tracing (Valient 2013), voxel cone tracing (Crassin et al. 2011), sparse probes (Silvennoinen & Lehtinen 2017) | Stated (citations) | p4–5 §2 and the paper's reference list (p26–28); all five are in the index's `references` and the references card; the IBL row makes the c2-proxies first sentence's subject visible (the narration's ibl entry is in the c2 sources). | verified |
| c10-recap | update demonstration shown while the recap says "Each texel blends in the cosine-weighted mean of its rays, keeping alpha of what it held" | Lab's | `demos/update.rs`: one texel's rays weighted by cosine, the readout before/weighted mean/α/now, the texel outlined in the atlas. | verified |

## Corrections made to the narration during this pass

| Beat | Before | After | Why | Evidence |
|---|---|---|---|---|
| c7-visibility | "keep a probe from hiding a point that sits **right at** its mean" | "…sits **near** its mean" | At exactly the raw mean the bound is 1 even without a bias; the mean bias (+0.02 m) keeps points within 2 cm of the mean fully visible and the variance floor keeps the bound from collapsing. "Near" is what the lab's biases do. | `ddgi_shading.wgsl:267-277`; `cpu.rs:297-322`; p14 |
| c2-cheb-math | "The paper biases the test by the mean and the variance, as variance shadow maps do." | Added "so a receiver near the mean is not hidden." | The sentence gave the fact and the next gave the lab's values, but not what the bias changes; the effect is the lab's stated one in c7-visibility. | p14; `ddgi_shading.wgsl:267-277` |
| c5-texel | "That cosine-weighted mean, times pi, is the irradiance…" | Added "The cosine weights over a hemisphere total pi." before it | The π was a conversion with no reason; ∫_hemisphere cos θ dω = π is the reason, and the lab's query multiplies by π. | `ddgi_shading.wgsl:333-334`; `README.md` "Simplified" |
| c6-atlas / c6-distance | The atlases and their colour channels/views were shown without saying what the colours mean or what the distance view can show | Added two sentences in c6-atlas: brighter = more light / farther; the distance view can show mean distance, mean square or spread, brighter where larger | The views were shown before their reading; the distance view's channel switches (mean → mean square → spread) were otherwise unexplained. | `demos/atlas.rs:103-124`; `text/en.ftl:129-130,152`; the `ddgiDistanceShow` values in `demos/atlas.rs` |
| c1-bounce / c7-visibility | "the sphere" for the blue scene object, next to "each sphere is one probe" | "the blue sphere" for the scene object; "small/probe spheres" for probes | The room contains a blue sphere (X's surface) and many small probe spheres; one word for both confused the picture and the listener. | `scenes/ddgi-room.toml:89-106`; probe radius `ddgi_shading.wgsl:63-65` |

## Claims re-verified unchanged (summary)

The 2026-12-06 check covered the remaining sentences; they are unchanged except for sentence splits and the
edits above. Re-read for this pass:

- **c1:** title, authors, venue, year (p1); indirect/global illumination (p2 §1); probes interpolated and leak
  (p2–3, Fig. 2); precomputed probes (p2–3); probes updated every frame, a few rays blended over time, distances
  kept, visibility from those distances (abstract p1; p6 §3; p8–10).
- **c2:** image-based lighting, hand-placed proxies, screen-space ray tracing, voxel cone tracing, sparse probes,
  light field probes, octahedral maps, irradiance probes and trilinear weights (p2–6 §1–2; Fig. 7); the VSM moments
  and one-tailed Chebyshev bound (p11, p14; Donnelly & Lauritzen 2006 Eq. 5), the example histogram and curves from
  the lab's seeded script (`script.rs:18-19,31-87`), no bias values in the paper (p14), and the lab's values.
- **c3:** uniform grid, power-of-two counts, per-axis spacing, cage recommendation (p8–9 §4.1); three steps per
  frame and all probes active in the paper's results (p8 §4; p9).
- **c4:** n rays on a spherical Fibonacci spiral, shared origin, one batch (p9 §4.2); 64 rays for the paper's largest
  scenes (Table 1, p19; lab default 64); cost independent of screen resolution (p4); surfels with position, normal
  and distance (p8, p10); the inset layout (lab, `demos/rays.rs`).
- **c5:** surfels shaded by the same routine as pixels, view direction to the probe (p10 §4.3), previous-frame probes
  (p8); Eq. 1's weights, blend and hysteresis (p10 §4.4); the lab's readout (before derived from Eq. 1, labelled
  `demos-update_old` in `text/en.ftl:133`); the lab's first-frame α = 0; 64 texels; high/low α trade-off and lag
  (p8, p10, p20 Fig. 12).
- **c6:** 8×8 irradiance and 16×16 distance maps, R11G11B10F / RG16F, one atlas per kind, one-texel gutters (p6 §3,
  Fig. 3); the lab's Rgba16Float (`shading.toml:158-178`; `README.md`); cosine-power lobe and 0.001 threshold
  (p10–11); the spread at lookup; 16×16 medium precision replacing 128×128×6 cube maps (p15).
- **c7:** closed room lit through its door (Fig. 7, p14); classic probes leak (Fig. 7c); eight cage probes weighted by
  position and direction (p13–14, Fig. 6); backface, Chebyshev visibility, moved test point, low-irradiance
  reduction and trilinear normalisation (p13–15); the readout's backface × visibility × trilinear → share
  (`demos/weights.rs`; `text/en.ftl:138`); probe count over resolution (p19 §6.1). (The "the panel splits each
  probe's weight into those factors" sentence refers to the three weight factors; the low-irradiance reduction scales
  the probe's irradiance and is shown in the irradiance row: `ddgi_shading.wgsl:327-334`.)
- **c8:** bounces recursive across frames, surfels read last frame's probes, lag in static views (p15 §5.3; p8); the
  lab's `ddgiMultiBounce` link (`ddgi_passes.wgsl:98-100`).
- **c9:** experimentation data on this machine, the panel (frame time and scene/overlay pass times; the lab's program
  dispatches are not listed among the passes — a recorded limitation below), classic vs DDGI weights (Fig. 7),
  more rays less noise (derived), fewer probes leaks (p19); four-bounce path-traced reference
  (`ddgi_passes.wgsl:245-246,283-300`, averaged while nothing moves); the experiment file
  (`experiments/weights.toml`) measures variants against the reference.
- **c10:** recap steps (all verified above); conclusion, assumption, its error growing with sparser probes, lag,
  future work (p25–26 §7, §7.1); the three takeaways; the 11 APA references from the index (all 11 shown on the
  references card, which fits).

## Limitations and classifications recorded

- **Eq. 1's printed lerp.** The text says new results come in at rate 1 − α (p10) and α = 0.85–0.98; the printed
  equation `lerp(old, sum, hysteresis)` conventionally puts α on the new term. The lab follows the text; the narration
  says "Written as the lab runs it" and "Eq. 1 as printed only sums them, so the lab divides by the weights' sum",
  which states the lab's normalisation. The printed argument order is a paper-internal inconsistency; it is not
  narrated as the lab's formula. Class: lab's reading of the text, recorded.
- **"The probe stores irradiance" vs the E/π texel.** The story's conceptual irradiance probes store irradiance
  (c2-cage: the point's irradiance is the weighted sum of what the eight probes store); the lab's texels hold the
  cosine-weighted mean radiance (E/π), and c5-texel says so and gives π × mean = irradiance; the query multiplies by
  π (`ddgi_shading.wgsl:333-334`). The two statements are the standard probe representation and the lab's scaling
  convention; c5-texel makes the convention explicit. No change.
- **Spherical Fibonacci construction.** The paper names the pattern (p9, citing McGuire et al. 2017b); it does not
  spell out the even-height/golden-angle construction. The narration describes the spiral's construction (derived
  from the named pattern, implemented in `ddgi_shading.wgsl:231-238`), not a quotation of the paper. No change.
- **Experimentation's numbers.** The chapter speaks no measured numbers (no times, errors, or ratios); the performance
  panel and the experiments file show them. "Four bounces" in c9-reference is the lab's reference path tracer's
  fixed depth (the lab's own choice, `ddgi_passes.wgsl:245-246`), not a measured result; "section six" is a section
  pointer. c9-methods keeps the required sentence ("These are the experimentation data run on this current machine,
  the one that recorded this video.").
- **c9 performance panel.** The panel times the frame (frame time) and the scene and overlay passes; the lab's DDGI
  program dispatches are not listed among the passes (`lab/src/renderer/inspect.rs:223-253`; guide note). The
  narration says only that the panel times the frame on this machine and speaks no numbers; it claims nothing about
  trace/update times. Recorded as a lab limitation, no change.
- **2D diagram callouts and clipped source cards (lab limitations).** The lab does not draw callouts on 2D diagram
  beats (`lab/src/ui/parts.rs:302-336`), and source cards stop adding entries near the bottom
  (`lab/src/ui/panel.rs:797-801`). The affected DDGI claims remain backed by chapter `sources` (with `previous-frame`
  added to c1's sources and `leaks` to c2's) and by callouts on 3D/math beats; the clipped entries are listed in
  `notes.md`. The references card fits (11 of 11). These are recorded in the ledger as out-of-scope (lab).
- **c2-cage's box volumes.** The narration says each trilinear weight is the volume of the opposite-corner box as a
  share of the cell; the weights are shown as shares and line thicknesses, but the boxes themselves are not drawn.
  The maths is standard (p14 "standard trilinear interpolation") and the values are the readout's; recorded as a P2
  in the ledger.

## Verdict

Every factual sentence of the current storyboard is verified (stated, derived, or the lab's choice, said as the
lab's); no claim rests on the refused authors' code or on unread code. The changes of 2026-12-09 and this pass are
recorded above with their paper (section/page/equation/figure) and lab (file:line) evidence. No open fact problem.
