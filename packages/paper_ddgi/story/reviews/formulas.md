# DDGI: formula comprehension review (`new-story` references/storytelling-formula-review.md), 2026-12-24

The two core equations of the story are **Eq. 1** (how a probe's rays become irradiance, updated over time) and
**Chebyshev's one-tailed bound** (how a point's visibility to a probe is tested from the stored distance moments).
Trilinear interpolation is a bridge (used by the query, taught on one point's cage); the mean/variance bias is a
stated bridge detail of the visibility test. Sources are the paper (JCGT 8(2), printed pages), the lab's WGSL and CPU
mirror, and the selftest (`selftest.rs`, report from this session's `selftest --timeline`).

## Gate table

| Equation and source | Kind | Question | Missing stage (before) | Mathematically checked? | Visual checked? | Fix | Verdict |
|---|---|---|---|---|---|---|---|
| Eq. 1: E′(t) = α E(t) + (1−α) Σ_r w_r L_r / Σ_r w_r (p10 Eq. 1; text p10; lab `ddgi_shading.wgsl`, `ddgi_passes.wgsl:106-148`) | Core | How do a probe's rays become the light it stores, and why keep part of the old value? | The mean and its normalisation were shown in c5-texel; the blend appeared in c5-eq1 before the reason (stability/flicker) in c5-hysteresis. The π conversion had no reason. | `selftest` `check_estimate` (cosine-weighted mean of 4096 rays under L = 1 + ω·a is 1 + (2/3)a·n in every texel), `check_furnace` (E = π·c through the query), `passes::check` (GPU vs CPU mirror of the update passes); `cpu.rs:215-226` and `ddgi_shading.wgsl:333-334` | c5-texel/c5-eq1: one texel, its direction arrow, the weighted rays thick/bright, the update readout (before from Eq. 1, this frame's weighted mean, α, now), the formula card; c5-all (the 64 texels, every probe); c5-hysteresis (α 0.95 → 0.5 while the sun turns, then the lag) | Added "The cosine weights over a hemisphere total pi." before "that mean, times pi, is the irradiance"; split the blend sentence; wrote the formula "as the lab runs it"; added "Eq. 1 as printed only sums them, so the lab divides by the weights' sum"; recorded the printed lerp's argument order (facts.md) | **TAUGHT** |
| Chebyshev's one-tailed bound: P(d ≥ t) ≤ σ² / (σ² + (t − μ)²) (Donnelly & Lauritzen 2006 Eq. 5; paper p11, p14; lab `script.rs`, `cpu.rs:307-322`) | Core | How much of a probe's rays can reach a receiver at distance t, knowing only the mean and mean square of the distances? | The bound was shown with its worked example; the paper's mean/variance bias was stated without what it changes. | `selftest` `check_chebyshev` (500 random distance sets × 8 receivers: the bound is never below the true share; the biased weight is in [0,1], 1 up to the biased mean, never below the unbiased bound); D&L 2006 Eq. 5 and Theorem 1; `script.rs:18-87` example | c2-cheb-math (math canvas): the example texel's histogram, μ and σ marked, the receiver at t, the true share P and the bound curve plotted, the marker dragged; c7-visibility: the test on the probe's stored distances; the weights dropping out | Added "so a receiver near the mean is not hidden" to the bias sentence; the math canvas's worked example and stress (bound falls, loose at a hidden receiver) were already there | **TAUGHT** |
| Trilinear interpolation: the eight cage weights (p9, p14 "standard trilinear interpolation"; lab `ddgi_shading.wgsl:290-334`) | Bridge | How are the eight probes around X combined? | The volume-of-the-opposite-box weights and their sum to one were told in c2-cage; the boxes are not drawn. | Standard trilinear weights; the lab's `tri` product and normalisation (`ddgi_shading.wgsl:306,324-334`); the readout shows the shares | c2-cage: X in its cell, the eight probes linked with percentages and line thickness, the point moved through the cell; c7-inputs/c7-crush: the readout's backface × visibility × trilinear → share | None required; the box itself is a recorded P2 (the weights' shares and the sum-to-one are shown) | **TAUGHT** (bridge) |
| Mean/variance-biased Chebyshev test (p14; values the lab's: `cpu.rs:299-300`, `ddgi_shading.wgsl:259-277`) | Bridge detail of the core bound | What do the paper's biases do when it gives no values? | The paper's sentence had no effect; the effect was only recalled in c7. | `ddgi_shading.wgsl:267-277`: mean +0.02 m, variance floor 1e-4 m²; `selftest` `check_chebyshev` biased-weight checks | The bound curve is unbiased (the paper gives no values); c7-visibility shows the visibility weights dropping; the effect on near-mean points is stated, not plotted | Added the effect to c2-cheb-math and corrected c7's "right at its mean" to "near its mean" | **TAUGHT** as a stated bridge; the bias's exact curve is not plotted (the paper gives none; the lab's values are stated) |

## Arc check, Eq. 1 (c5-texel → c5-all → c5-hysteresis)

- **Need.** c5-texel asks how a probe's rays become the light it stores: each ray counts by the cosine to the texel,
  the weighted mean is this frame's estimate, and the irradiance is π times it; Eq. 1 as printed only sums, so the
  lab divides by the weights' sum. c5-eq1 then asks how that estimate enters the texel's old value; c5-hysteresis
  gives the reason (stability vs following a change; the lag the paper accepts).
- **Anchor / Construct.** One texel of probe 140: its direction arrow, its 64 rays, the rays drawn thick and bright
  by weight; the weighted mean; the blend: keep α of the old value, take 1 − α of the new mean; "written as the lab
  runs it"; α = 0.85–0.98 (p10).
- **Name and show.** The formula card (caption) and the update readout show E′(t) = α E(t) + (1−α) ΣwL/Σw; the
  readout's "before" is labelled as derived from Eq. 1 (`text/en.ftl:133`).
- **Work.** The readout works one texel's numbers: before, the rays' weighted mean, α, now; the texel outlined in the
  atlas; the selftest's estimate check holds the mean term to the analytic answer.
- **Stress.** α 0.95 → 0.5 while the sun turns: high α is stable but slow; low α follows quickly but flickers; the
  lag flows into place after a change, accepted by the paper (p8, p10). The lab's first-frame α = 0 (the lab's start).
- **Land.** Every texel of every probe, every frame; the atlases feed the query; the recap (c10-recap) replays it
  with the update demo.
- **Source fidelity.** Printed Eq. 1 is a raw sum and its lerp argument order differs from the text's 1 − α; the
  lab's normalisation and α placement are stated as the lab's ("Written as the lab runs it"; "Eq. 1 as printed only
  sums them"). No authors'-code claim remains.

## Arc check, Chebyshev's test (c2-cheb-math → c7-visibility)

- **Need.** c2-cheb: how much of a texel's many rays reach a receiver at distance t, from the two moments a variance
  shadow map keeps. c2-cheb-math works an example texel; c7-visibility uses it on a probe's distances toward X.
- **Anchor.** A seeded example texel (three quarters near a wall 2.1 m, a quarter near an edge 0.9 m; `script.rs`);
  its histogram; μ and σ marked; the receiver at t; P(d ≥ t) and the bound.
- **Construct.** From the mean and mean square: σ² = E[d²] − μ². For t beyond μ, Chebyshev's one-tailed inequality
  bounds P; the formula is said in words and shown (`P(d ≥ t) ≤ σ²/(σ² + (t − μ)²)`); the bound is the upper curve.
- **Work.** t moves 1.5 → 1.9; P and the bound read off; at t = 2.2 the test calls a hidden receiver partly visible
  (it is only a bound); up to the mean it is 1; the paper's bias and the lab's small values; `selftest` `check_chebyshev`
  verifies the inequality and the biased weight.
- **Stress.** As t moves past the mean the bound falls; before the mean it is 1; the looseness is shown at a hidden
  receiver and explained (the bound is not exact).
- **Land.** DDGI applies the test to every probe a point reads, with the probe's stored distances (c7-visibility,
  p14).
- **Source fidelity.** D&L 2006 Eq. 5/Theorem 1; the example data is the lab's seeded values, labelled as a made-up
  texel on the canvas ("a made-up texel's rays (seeded)"); the bias values are the lab's (the paper gives none).

## Verdict

Eq. 1 and Chebyshev's bound are **TAUGHT**; trilinear and the bias pass as bridges. The two gaps that mattered for
the ear were the unexplained π conversion and the bias's effect; both were fixed in this pass. The one remaining
limitation is that the biased weight's curve is not plotted (the paper gives no values; the effect is stated and the
selftest checks it).
