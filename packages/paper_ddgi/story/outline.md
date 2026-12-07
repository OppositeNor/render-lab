# DDGI: outline

Phase 2 (`new-story`, `references/outline.md`; `new-story-paper`, "The chapters of a paper's story"). Citations are
the paper's printed pages and sections now; they become index keys (source-index.json) in Phase 4. "Ref. code" is the
paper's supplement. Budgets are `target=` seconds, about 1.2 × the narration.

## Listener card

A graphics programmer who has written a real-time renderer with physically based shading: knows the GPU pipeline,
compute passes, depth and G-buffers, shadow maps, BRDFs and irradiance, Monte Carlo integration, and what a ray
tracing API does. Hears each sentence once, at speaking speed, and cannot scroll back. Terms defined where first
said: global illumination (recalled), irradiance probe, probe grid and cage, light leak, octahedral map, atlas and
gutter, hysteresis, surfel, cosine lobe and cosine-power lobe, distance moments (mean and mean square), Chebyshev's
inequality, visibility weight, backface weight, normal (and view) bias, weight crush, bounce. Per chapter, the one
question it answers is in its heading.

## Knowledge level

Known (`[audience]`): GPU compute and passes, the frame, depth, G-buffer, shadow maps, irradiance, Monte Carlo,
hardware ray tracing, grids. Recalled in a sentence: global illumination (c1), the rendering equation's diffuse
case (c1), cube maps (c2).

Taught here, each with a demonstration (Phase 3):

| Topic | Chapter, beats | Seconds |
|---|---|---|
| `gi-probes` irradiance probes and trilinear interpolation | c2: the question (light at points nobody stored), intuition (thermometers in a room), one probe, eight probes, trilinear sweep | ~110 |
| `gi-probe-visibility` why probes leak | c2: the room, a probe behind the wall lights the floor; Fig. 7 c | ~60 |
| `rt-octahedral` octahedral maps | c2 brief (sphere → octahedron → square, one direction followed); used c6 | ~70 |
| `rt-filterable-shadows` VSM's Chebyshev test | c2: the question (how much of a filtered region is nearer than me), intuition, a worked example with one texel's mean and variance, the bound plotted against t, its limit (bleeding) | ~120 |
| `gi-probe-depth` distance moments in probes | c6 (stored), c8 (read) | in chapter budgets |
| `gi-probe-tracing` updating probes by rays | c4–c5 | in chapter budgets |
| `gpu-amortize` amortizing over frames (hysteresis) | c5 | in chapter budgets |
| `gi-multibounce` bounces across frames | c9 | in chapter budgets |

## Architecture map

`diagrams/ddgi.toml`: probe grid → **trace** (n rays per probe, rotated Fibonacci) → **shade surfels** (direct +
indirect from last frame's probes) → **update** (blend irradiance; blend distance and distance²) → probe atlases →
**sample** (8-probe cage, weights) → camera pixels; and atlases → shade surfels (the feedback loop that makes
bounces). Light (radiance, irradiance) warm colours; distances blue; geometry grey; probes white spheres. Same names
and colours in every chapter.

## Chapters

### 1. Introduction (target 150) — what problem does this paper solve, and how?

- Title card: "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields", Majercik, Guertin,
  Nowrouzezahrai, McGuire, JCGT 2019 (p1, p30). Visual: the card, then the closed room.
- Indirect light, recalled: light that bounces off a surface lights another (p2 §1). Visual: the room direct only,
  then with indirect (`ddgiIndirect` 0 → 1).
- The problem: probes and lightmaps store light at a few places and interpolate; without visibility they leak light
  and shadow (p3 §1, Fig. 2). Visual: the closed room lit through its door, classic probes: light on the back wall
  where none reaches (Fig. 7 c redrawn), a wipe to DDGI (Fig. 7 f).
- Precomputed probes cannot follow moving lights or objects (p2–3). Visual: the sun turns, the teapot moves; baked
  probes stay wrong (`ddgiFreeze`).
- How it solves it, in two sentences: ray trace a few rays per probe each frame and blend them in; weight each probe
  by whether it can see the point, from distances the probes also store (abstract p1; p6 §3). Visual: the probe grid,
  rays fanning out.
- Contributions (p4 §1) on screen, in plain words: (1) probes that update with dynamic occlusion; (2) rays per probe,
  independent of screen resolution; (3) an interpolation robust to changing geometry and lighting; (4) results close
  to path tracing; (5) reference shaders.
- What the story teaches, what to know, what the viewer gains; the architecture map.

### 2. Related work (target 420) — what does DDGI build on, and what does it replace?

- Brief, grouped (p4–6 §2): image-based lighting and probes with artist-placed proxies [Martin & Einarsson 2010;
  Lagarde & Zanuttini 2012; Hooker 2016]; screen-space ray tracing fails off screen [Valient 2013]; voxel cone tracing
  leaks between voxels [Crassin et al. 2011]; precomputed sparse probes [Silvennoinen & Lehtinen 2017]. Visual: a card
  per group, the room showing what each lacks.
- **Irradiance probes, taught** (foundation; p2–3; McGuire 2017 §5.2): the question; intuition; one probe's
  irradiance as a direction-to-colour sphere; eight probes around a point; trilinear weights as volumes, the point
  moved through the cell (exploration); the rule; the limit: the leak (a probe behind the wall); link back.
- **Light field probes** (McGuire et al. 2017): probes that also store distance, so a lookup can tell a probe sees the
  point; precomputed (LFP §3, p3; DDGI p2, p5). Visual: one probe's distance map as a blue sphere.
- **Octahedral maps** (Cigolle et al. 2014 Listings 1–2; DDGI p6): sphere → octahedron → unfold to a square; one
  direction followed onto its texel.
- **Chebyshev's test, taught** (foundation; Donnelly & Lauritzen 2006 Eq. 5, §3.1; DDGI p14): the question;
  intuition (from an average and a spread, the most that can reach at least as far as the receiver); worked example: one texel's distances, their
  mean and mean square, σ², the bound at three receiver distances; the rule P(x ≥ t) ≤ σ²/(σ² + (t − μ)²); the limit:
  light bleeding; link back: DDGI applies it to each probe's distances.

### 3. The probe grid (target 120) — where do the probes go, and which ones does a point use?

- Probes at the vertices of a uniform 3D grid, power-of-two counts per axis, per-axis spacing (p8 §4.1). Visual: the
  grid in the room; counts and spacing swept.
- A point's cage: its cell's eight probes (p9). Visual: click a point, its cage lit.
- At least one full cage per room; 1–2 m for human scale; probes in walls are tolerated (p9). Visual: a probe inside
  the wall, marked.
- The per-frame loop in three steps (p8 §4); the map.

### 4. Probe rays (target 150) — how does a probe sample the scene each frame?

- n rays from each probe's centre, directions on a spherical Fibonacci spiral (p9 §4.2; ref. code GEN:42-55). Visual:
  one probe, rays drawn as the spiral builds point by point (`ddgiRays` 8 → 256).
- Randomly rotated each frame, so over frames the directions cover the sphere (p9; one rotation per frame, ref. code
  C:388). Visual: three frames' rays overlaid.
- All probes, every frame, same n (p9, p16); throughput independent of the screen (contribution 2). Visual: the whole
  grid tracing.
- What a ray keeps: a surfel, its position and normal, and its distance (p8). Visual: hit points as small discs.

### 5. Shading surfels and blending them in (target 240) — how do a probe's rays become irradiance?

- Surfels shaded by the same routine as camera pixels: direct light plus indirect from last frame's probes; view
  direction toward the probe; no AO; glossy folded into matte (p10 §4.3, p13, p16). Visual: surfel discs coloured by
  their radiance.
- **Eq. 1, the core equation** (p10 §4.4): one texel of one probe, its direction; each ray's cosine weight max(0, texel ·
  ray) as a bar; the weighted sum; the blend with the old value at rate 1 − α (α 0.85–0.98). Worked on one texel,
  then all 64 texels of the probe, then all probes. Visual: the probe's octahedral 8×8 map filling; the `ddgiStep`
  readout.
- Hysteresis: high α, stable but slow; low α, fast but flickering (p10). Visual: `ddgiHysteresis` 0.5 → 0.98 while the
  sun turns.
- Lag: light "flows" after sudden changes (p8). Visual: the door shut (`ddgiDoor`), the light fading over frames.

### 6. The atlas and the distances (target 180) — what does each probe store, and how?

- Irradiance 8×8, distance and distance² 16×16, octahedral, one atlas per kind, one-pixel gutters for bilinear
  filtering (p6 §3, Fig. 3). Visual: the atlas inset, one probe's tile outlined, a gutter texel's source lit.
- Distance and distance² from the same rays, with a sharper cosine-power lobe (p10–11; power 50 in ref. code UPD:98).
  Visual: the lobe drawn on the sphere, power 1 → 50; the depth tile sharpening.
- Why so small: the weights let 16² medium precision replace large depth cube maps (p15). Visual: resolution sweep.

### 7. Reading the probes: the weights (target 300) — how does a pixel read the probes without leaks?

- The query's inputs: point, normal, view direction (p10, p13 Fig. 6). Visual: Fig. 6 redrawn in 3D on the teapot.
- **The interpolant, the core equation** (p13–15; ref. code SAMP:111-242), Fig. 7's progression, each weight a toggle:
  classic trilinear (leaks) → + backface → + Chebyshev visibility → + bias. For each: the problem it fixes, the
  worked probe (one of the eight), its weight bar, the image change.
  - Backface: soft, falls off as the normal turns away from the probe (p13).
  - Visibility: the probe's mean and mean-square distance toward the point, Chebyshev's bound, only when farther than
    the mean (p14; c2's test reused).
  - Bias: move the test point off the surface along the normal (and toward the viewer) (p14, Fig. 6).
  - The crush of low values (p14) and the epsilons (p15).
  - Trilinear last; normalise.
- One shaded point followed back through everything: its cage, its weights, the texels it reads.
- Probe count matters more than resolution (§6.1, Figs. 9–11). Visual: count and resolution sweeps.

### 8. Bounces (target 90) — how does the method reach many bounces?

- Each frame's surfels read last frame's probes, so each frame adds a bounce (p15 §5.3, Fig. 4). Visual: direct /
  one bounce / converged (`ddgiBounces`).
- The lag in static views; per-bounce collection possible (p15).

### 9. Divergence (target 180) — where does the reference code differ from the text?

- Both cited on screen per row (story/divergences.md): Eq. 1 normalised by Σw and its lerp weight; the 0.001 vs 1e-6
  threshold; the backface floor 0.2; the crush on weights, not on irradiance; Chebyshev cubed, without bias; the
  bias's view term (text vs Fig. 6 vs code). Each shown as a toggle beside the paper's reading where it changes the
  image. The lab follows the text where it is specific, the code where the text is silent, and says which.
- Listed briefly: energy factors 0.95 and 0.85, sqrt-space blending, ray start 0.08, distance clamp.

### 10. Experimentation (target 150) — how does it compare on this machine?

- "These are the experimentation data run on this current machine." No numbers spoken.
- Classic probes vs DDGI vs the path-traced reference (Figs. 7, 13); the weights' ablation (Fig. 7, Fig. 8); probe
  count and resolution (Figs. 9–11); hysteresis under a moving light; the performance panel per pass (Table 2's
  passes).

### 11. Conclusion (target 130) — what should you remember?

- Recap: the map walked again, each mechanism on in order.
- The paper's conclusion and assumption (incident light at a point ≈ at mutually visible probes; error grows as probes
  thin out), its limits (lag), future work (adaptive probe updates, glossy paths) (p25–26).
- Three takeaways: probes leak because they lack visibility, so store distances and test them; a few rays per probe
  each frame, blended over time, keep probes current; reading back is where quality is won: weights for facing,
  visibility, and bias.
- References card (APA).

## What changes, and what it changes

- `ddgiWeights` (classic / + backface / + visibility / + bias): the leak on the back wall and under the teapot.
- `ddgiHysteresis` 0.5–0.98: flicker vs lag when the sun turns.
- `ddgiRays` 8–256: noise in the probes (flicker) at fixed hysteresis.
- `ddgiProbeCounts` 2×2×2 → 8×4×8: leaks and indirect shadow detail (Fig. 9's finding).
- `ddgiDepthSharpness` 1–50: the depth tile's sharpness and leaks at thin walls.
- `ddgiBias` 0–0.5: self-shadow (too small) vs passing through thin occluders (too large) (ref. code SAMP:130-139).
- `ddgiBounces` 0/1/∞: Fig. 4.

## Worth a detailed demonstration

Eq. 1 on one texel; the octahedral fold on one direction; Chebyshev on one texel; the eight weights at one point;
the leak through a wall by one probe.

## The tools it needs

Probe spheres (irradiance-coloured, click to pick), rays and surfel discs, the octahedral map of one probe as a
sphere and as a tile, the atlas inset (GPU image kind), weight bars for the eight probes, the cosine and cosine-power
lobes, a Chebyshev plot (math canvas), the architecture map, readouts for one texel and one point.

## Demonstrations needed (Phase 3)

`room` (final), `probes` (classic irradiance probes, the leak), `octahedral`, `chebyshev` (math canvas), `rays`,
`update` (Eq. 1 on a texel), `atlas`, `weights` (Fig. 7 progression), `bounces`, `divergence`, `compare`
(reference, performance panel).
