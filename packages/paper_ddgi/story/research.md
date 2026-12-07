# DDGI: research

Phase 1 of the story (`new-story-paper`, `references/reading.md`). Citations are the article's printed pages, 1 to
30 (PDF page *n* is printed page *n*), with section and equation or figure. "Supp." cites the paper's supplemental
code by file and line.

## 1. The edition

- Zander Majercik, Jean-Philippe Guertin, Derek Nowrouzezahrai, and Morgan McGuire. 2019. *Dynamic Diffuse Global
  Illumination with Ray-Traced Irradiance Fields.* Journal of Computer Graphics Techniques (JCGT) 8, 2, 1–30.
  http://jcgt.org/published/0008/02/01 (p30). Received 2018-12-22, recommended 2019-03-11, published 2019-06-05
  (p30). JCGT assigns no DOI.
- The PDF is the JCGT article (LaTeX, 30 pages, created 2019-06-03), SHA-256
  `d5e27ff2eb43ab197127f2911f1fac49e475274e1effed9d9a28a4ed8eab411d`. Licence: CC BY-ND 3.0 (p30): no figure is
  reproduced; quotes stay short.
- Supplemental material (p29): `supplement.zip` (SHA-256
  `51cbd6ba49cccb6f92114affc4fad8e4d3af74807e72d0eca5a74480d2255a46`), the video `DynamicLightFieldProbes.mp4` and the
  code: `sampleIrradianceField.pix` (irradiance from the probe grid), `IrradianceField_generateRandomRays.pix` (probe
  rays), `IrradianceField_updateIrradianceProbe.pix`, `IrradianceField.h/.cpp` (ray-cast and generation setup),
  `GridHelpers.glsl`, `util.glsl`. §5 says it does not give every detail or parameter and points to this code "as a
  supplemental reference for the exact technical details" (p11 §5): the story treats the supplement as part of the
  edition, cited as such, and says so where a step is the code's and not the text's. The code files carry no licence
  header: read and cited, never copied.
- Authors' code: the supplement above. Its divergences from the paper's text are `story/divergences.md`.

## 2. Abstract, introduction, conclusion

**The problem** (p2–3 §1, Fig. 2). Real-time GI reads lighting from precomputed spatial-angular structures
(lightmaps, irradiance and radiance probes, voxels); in complex visibility they leak light and shadow, because they
are undersampled and "lack visibility information" (p3): a probe's irradiance is interpolated to points it cannot
see. Workarounds are manual (probe and proxy placement, post-processing) and do not survive dynamic geometry and
lighting (p2–3). Light field probes [McGuire et al. 2017b] add visibility but are precomputed: fixed lighting and
geometry, and their interpolation can still alias and leak (p2). In the lab: a room lit through one opening, classic
irradiance probes leaking light onto the walls behind (Fig. 7 c), beside DDGI (Fig. 7 f).

**How it solves it** (abstract p1; p3 §1; p6 §3). Keep a grid of probes, each storing octahedral maps of irradiance
and of the mean and squared distance to the nearest geometry; update them every frame by ray tracing a few rays per
probe and blending the results in over time; read them with an interpolation weighted by visibility, a Chebyshev test
on the stored distance moments, as variance shadow maps do.

**Contributions** (p4 §1, the paper's list):
1. Irradiance probes extended with dynamic occlusion, updated incrementally with a compact GPU data layout and
   schedule, for converged "infinite"-bounce diffuse GI (§3–4, §5.3; p6–11, p15).
2. Ray tracing probes independently of the screen resolution and frame rate, avoiding the cost of denoising or
   prefiltering large spherical textures (§4.2, §4.4; p9–11).
3. A spatial interpolation, occlusion, and filtering scheme robust in scenes with changing geometry and lighting
   (§5.2, p12–15, Fig. 6, Fig. 7).
4. An evaluation: with ray-traced glossy reflections, results close to path tracing (§6, p15–25).
5. Reference shaders, from the G3D engine (the supplement).

**Claimed results** (the paper's, on its setup: GeForce RTX 2080 Ti, 1920×1080). Full GI in dynamic scenes visually
comparable to path tracing, 6 ms per frame against 1 min (Fig. 1, p1); ray throughput above 1.5 GRays/s (Table 1,
p19); 2.6 ms for its indirect-light passes with 32×8×32 probes, 64 rays each (Table 2, p19); probe count matters more
than probe resolution (§6.1, p19); 11-bit float texels match 16-bit at less storage (§6.3, p21). The story speaks no
numbers.

**Conclusion, limitations, future work** (p25–26 §7, §7.1). No light or shadow leaks; a ray tracer complements
rasterization for incoherent visibility. The assumption: the incident light at a point is like that at the
surrounding probes when they see each other; its error grows as probes get sparser (p25, Fig. 9). Indirect light lags
("flows") after sudden visibility changes, accepted as a perceptual trade-off (p8 §4); multi-bounce lag in static
views (p15 §5.3). Future work: alternative glossy paths (shortened rays, SSR, LODs), and adaptive probe selection,
e.g. culling probes by their stored distances (p25–26 §7.1).

## 3. Related work

| Work (APA key) | What it does | Relation | Depth | Where discussed |
|---|---|---|---|---|
| McGuire, Mara, Nowrouzezahrai & Luebke 2017 (light field probes) | precomputed probes storing radiance, normals, and distance in octahedral maps; world-space ray tracing through them; visibility-aware irradiance queries | **builds on** (placement, encoding, moments; extends to dynamic) | **foundation, in depth** | p2, p5, p6, p8, p12–13, p15, p25 |
| Donnelly & Lauritzen 2006 (variance shadow maps) | store depth and depth²; Chebyshev's inequality bounds the lit fraction; filterable | **builds on** (the visibility weight, §5.2) | **foundation, in depth** | p11, p14 |
| Cigolle et al. 2014 (octahedral unit vectors) | sphere to unit square by an octahedron | builds on (the probe textures' parameterization) | foundation, brief (one view) | p6 |
| Martin & Einarsson 2010; Ritschel et al. 2009; McAuley 2012; Hooker 2016; Reinhard et al. 2006 (image-based lighting, probes) | dense probes storing spherical (ir)radiance, prefiltered | improves on (adds visibility, no manual placement) | context | p4–5 |
| Lagarde & Zanuttini 2012 (parallax-corrected cubemaps, proxies) | artist-placed proxies warp probe lookups; proxies bound blending | alternative (manual) | context | p4 |
| Valient 2013 (screen-space ray tracing) | pixel-accurate reflections from the screen | alternative, fails off-screen | context | p5 |
| Silvennoinen & Lehtinen 2017 | dynamic lighting from sparse radiance probes, precomputed local reconstruction | competes (coarse dynamic occluders, placement from static geometry) | context | p5 |
| Ritschel et al. 2008 (imperfect shadow maps) | sparse low-res visibility for VPL indirect light | context | context | p5 |
| Crassin et al. 2011 (voxel cone tracing) | cone-traces a voxel octree for indirect light | motivation; DDGI ≈ tracing a "spherical voxelization" with explicit distances, no leaks | context | p5–6 |
| Stachowiak & Uludag 2015; Wyman 2005; Toth et al. 2015; Jendersie et al. 2016 | environment-map Monte Carlo methods | generalized by world-space probe tracing | context | p6 |
| Evangelakos 2015; Donow 2016 | single-probe tracing accuracy; multi-probe traversal | preliminary validation | context | p6 |
| Crassin et al. 2015 (CloudLight) | amortized indirect light; lag acceptable to viewers | supports the temporal lag trade-off | context | p8 |
| Akenine-Möller et al. 2018 (RTR4) | irradiance and its probes; cosine-lobe update | reference for irradiance | context | p10–11, p13 |
| Shanmugam & Arikan 2007 (SSAO) | screen-space ambient occlusion | optional local occlusion on camera pixels only | context | p13 |
| Thaler 2011; Donnelly & Lauritzen 2006 | deferred direct light with VSM shadows | the direct-light pass | context | p11 |
| Andersson & Barré-Brisebois 2018; Schmid et al. 2019 | production ray-traced reflections | future-work glossy paths | context | p15, p25 |

APA references (7th ed.):

- Majercik, Z., Guertin, J.-P., Nowrouzezahrai, D., & McGuire, M. (2019). Dynamic diffuse global illumination with
  ray-traced irradiance fields. *Journal of Computer Graphics Techniques, 8*(2), 1–30.
  http://jcgt.org/published/0008/02/01/
- McGuire, M., Mara, M., Nowrouzezahrai, D., & Luebke, D. (2017). Real-time global illumination using precomputed
  light field probes. In *Proceedings of the 21st ACM SIGGRAPH Symposium on Interactive 3D Graphics and Games* (Article
  2). ACM. https://doi.org/10.1145/3023368.3023378
- Donnelly, W., & Lauritzen, A. (2006). Variance shadow maps. In *Proceedings of the 2006 Symposium on Interactive 3D
  Graphics and Games* (pp. 161–165). ACM. https://doi.org/10.1145/1111411.1111440
- Cigolle, Z. H., Donow, S., Evangelakos, D., Mara, M., McGuire, M., & Meyer, Q. (2014). A survey of efficient
  representations for independent unit vectors. *Journal of Computer Graphics Techniques, 3*(2), 1–30.
  http://jcgt.org/published/0003/02/01/
- Crassin, C., Neyret, F., Sainz, M., Green, S., & Eisemann, E. (2011). Interactive indirect illumination using voxel
  cone tracing. *Computer Graphics Forum, 30*(7), 1921–1930. https://doi.org/10.1111/j.1467-8659.2011.02063.x
- Silvennoinen, A., & Lehtinen, J. (2017). Real-time global illumination by precomputed local reconstruction from
  sparse radiance probes. *ACM Transactions on Graphics, 36*(6), Article 230. https://doi.org/10.1145/3130800.3130852
- Hooker, J. (2016). *Volumetric global illumination at Treyarch* [Conference presentation]. Advances in Real-Time
  Rendering, SIGGRAPH 2016, Anaheim, CA, United States.
- Akenine-Möller, T., Haines, E., Hoffman, N., Pesce, A., Iwanicki, M., & Hillaire, S. (2018). *Real-time rendering*
  (4th ed.). A K Peters/CRC Press.
- (The context works' references are written into the index's `references` in Phase 4, from the paper's list p26–29.)

### The foundations, read at their sources

**Light field probes** (McGuire et al. 2017; PDF pages 1–11, no printed numbers, no numbered equations).
- Placement: a regular grid in the scene's bounding box; jitter never required, the tracer disregards fully occluded
  probes (§3, p2). Results use naïve uniform grids, e.g. 4×4×4, 8×2×8 (Table 1, p9).
- Storage (§3 "Implementation Details", p3): light field probes keep radiance R11G11B10F, normal RG8 (octahedral),
  radial distance R16F, 1024² octahedral maps; the *irradiance* probes keep RGB irradiance with radial distance and
  squared radial distance (16-bit float) for "the Chebychev test", 128² (§6, p6). Octahedral mapping per Cigolle et
  al. 2014: about four times less space than cube maps at equal quality (p3). Built by rendering high-resolution cube
  map faces and resampling them (p3): precomputed once, 1–2 min per scene (§6, p9); only static objects cast indirect
  light (p8).
- Irradiance query (§5.2, p6): trilinear over the 8-probe cube, times a clamped dot of the normal with the direction
  to the probe ("spatially-smooth backface test"), times a Chebyshev test on the filtered moments, "spherical
  analogues of a variance shadow map test", σ² = |E[r]² − E[r²]|; normalized by the sum. Distance moments filtered with
  a cosine-power lobe (p6, Fig. 8). No formulas given: it defers to its code supplement (p6).
- Leaks it names (§6 "Light leaking", p7, Figs. 10–13): probes inside objects leak darkness; probes in free space near
  rapid visibility changes leak light through walls. Multi-bounce by re-rendering probes with its own shading (§3, p3).
- So DDGI's differences from it (p2, p5): probes updated per frame by ray tracing instead of precomputed; 8² and 16²
  maps instead of 128² and 1024²; Eq. 1's hysteresis; the extra weights (the crush, the bias) of §5.2; no tracing
  *through* probes for glossy light (DDGI traces geometry).

**Variance shadow maps** (Donnelly & Lauritzen 2006, the I3D paper, 5 pages, the user's copy 2026-12-06; pages are
the PDF's 1–5).
- Store the mean and mean square of the depth distribution, M₁ = E(x), M₂ = E(x²) (§3, p2, Eqs. 1–2); μ = M₁,
  σ² = M₂ − M₁² (Eqs. 3–4). Because the moments are linear in the distribution they can be filtered like colour
  (mipmaps, anisotropic filtering, blur) (§1, p1–2; §3, p2).
- Theorem 1, one-tailed Chebyshev: for t > μ, P(x ≥ t) ≤ p_max(t) ≡ σ² / (σ² + (t − μ)²) (§3, p2, Eq. 5); P(x ≥ t) is
  the fraction of the filter region that does not occlude a receiver at depth t (p2).
- Planar occluder at d₁ over a planar receiver at d₂, p the fraction of the filter left unoccluded: μ, E(x²),
  σ² = (p − p²)(d₂ − d₁)², and p_max(d₂) = p exactly (§3.1, p2–3): the worked example the story can animate.
- Used as the light's scale: unshadowed when the receiver's depth < μ, else × p_max (§4 step 4, p3).
- Light bleeding: p_max > 0 whenever σ² > 0; noticeable with large variance, high depth complexity (§5.1, p4, Fig. 4).
- Numerical stability: E(x²) ≈ E(x)² cancels; artifacts sometimes with fp16, never with fp32 (§5.3, p4) — DDGI stores
  RG16F at probe scale (p6) and says 16² medium precision has no numerical issues thanks to its weights (p15).
- In DDGI: x is the distance a probe's rays travel near a direction (the moments a texel stores), t the distance from
  the probe to the shading point; the bound is the visibility weight (paper p14; the formula, |μ² − m2|, and the cube
  are the reference code's, SAMP:186-195, which cites Eq. 5).

**Octahedral mapping** (Cigolle et al. 2014, JCGT open access, fetched 2026-12-06 into the user's papers; the
2014-05-16 corrected PDF, p30). Project the unit vector onto the octahedron |x|+|y|+|z| = 1, keep x, y; fold the
lower hemisphere (z < 0) over the diagonals: p ← (1 − |p.yx|)·signNotZero(p) (§3, p12–13, Listing 1); decode by
v = (p, 1 − |p.x| − |p.y|), unfolding where v.z < 0, then normalise (Listing 2). The lab writes its own WGSL of these
formulas (they are the method; its code is the lab's) and cites Listings 1–2. The supplement's `octahedral.glsl` is
not provided.

## 4. The method, step by step

Supplement files: **H** `IrradianceField.h`, **C** `IrradianceField.cpp`, **GEN** `IrradianceField_generateRandomRays.pix`,
**UPD** `IrradianceField_updateIrradianceProbe.pix`, **SAMP** `sampleIrradianceField.pix`, **GH** `GridHelpers.glsl`,
**U** `util.glsl`. Each step: what the text states (stated), what the supplement adds (the edition's code, said as
"the reference code"), and **Lab**: what the lab does where both leave a gap.

### 4.0 The frame (p8 §4; C:309-319)

Per frame: (1) generate and trace n rays from each of m active probes, storing up to n·m hits as surfels with position
and normal (§4.2); (2) shade the surfels with direct and indirect light, by the same routine as camera pixels (§4.3,
§5); (3) blend the shading, distance, and squared distance into each probe's octahedral texels (§4.4) (p8). All probes
are active in the paper's results, so its timings are an upper bound (p8, p9). Surfel shading reads the *previous*
frame's probes: bounces amortize over frames and changes blend smoothly; the cost is lag ("flow") after sudden
visibility changes (p8). Reference code order: generate rays, trace + shade, update irradiance, then depth (C:309-319,
C:476-487). Final shading reads the probes in the camera pass (§5; not in the supplement).

### 4.1 Probe grid (p8–9 §4.1; GH, C:90-166, C:280-290)

Probes at the vertices of an axis-uniform 3D grid, power-of-two count per axis (bitwise indexing), per-axis spacing
(p8). Probes inside walls are "ignored by visibility-query metrics" (p9). Any placement works in principle, e.g.
tetrahedral grids (p9). Each point has a "cage" of the 8 vertices of its cell; recommend at least one full cage per
room; 1–2 m spacing for human-scale scenes (p9). Reference code: position = start + step·coord, step = (hi−lo)/(count−1)
(C:280-281, GH:211-213); index = x + y·cx + z·cx·cy (GH:122); default 4×2×4 (H); counts must multiply to a power of
two (C:275). **Lab**: a grid fitted to the room, power-of-two counts, a probe sphere view.

### 4.2 Probe rays (p9 §4.2; GEN, C:384-388)

n directions per probe from a "stochastically-rotated Fibonacci spiral", shared origin at the probe centre, laid out
thread-coherently, cast in one batch; all probes, same n, every frame (p9). Ray-count sub-sampling was tried and
dropped for simplicity (p9). Reference code: spherical Fibonacci, i = 0..n−1: φ = 2π·frac(i(Φ−1)), Φ = (√5+1)/2,
cos θ = 1 − (2i+1)/n (GEN:42-55, after Keinert et al. 2015); **one** random rotation (random axis, random angle) per
frame shared by all probes (C:388); t_min 0.08, t_max ∞ (GEN:101-104); texture rays×probes (GEN:97-98). n = 64 by
default (H), 64 for the largest scenes (Table 1, p19). Backfaces not culled (C:411, 461, 472). **Lab**: hardware ray
queries; same.

### 4.3 Surfel shading (p10 §4.3, p13, p16)

Same shading routine as camera pixels; input position, normal, and view direction = surfel to probe centre (p10).
Direct light by deferred shading with shadow maps (p11 §5.1); indirect from the probes (§5.2) of the previous frame
(p8). No AO on surfels (p13). Glossy energy added to matte on second-hit surfaces (p16). Misses: the sky (reference
code, C:439-440). Reference code adds an energy factor 0.85 on the probe-sampled indirect (C:7-10, SAMP:240) and 0.95
on ray radiance (UPD:70-77). **Lab**: the lab's sun and shadow (its own shading); emissive area light seeded through
the probes as §5.1 allows (optional).

### 4.4 Probe update — Eq. 1 (p10–11 §4.4; UPD, C:490-536) — core equation

Stated: blend each texel at rate 1−α, α the hysteresis, 0.85–0.98 (p10):
newIrradiance[texelDir] = lerp(oldIrradiance[texelDir], Σ_rays max(0, texelDir·rayDir)·rayRadiance, hysteresis) (Eq. 1).
Irradiance and depth texels are updated against a cosine lobe; depth and depth² additionally "sharpened" by a
cosine-*power* lobe; texels weighted below 0.001 not updated (p10–11). Reference code (UPD:73-117): per texel
direction ω_t, per ray: w = max(0, ω_t·r̂) (irradiance) or w = max(0, ω_t·r̂)^50 (depth, `depthSharpness` 50, H);
sums divided by Σw (a weighted **mean**, not Eq. 1's raw sum); stored = h·old + (1−h)·mean (hardware blend, C:493);
first frame h = 0 (C:499); skip below 1e-6 (not 0.001); distance d = min(maxDistance, |p − (hit + 0.01 n)|), misses
d = maxDistance, maxDistance = 1.5 × length(box / probe counts) (C:164-166; the lab: 1.5 × the diagonal between neighbouring probes). Derived: the irradiance texel holds Σcos·L/Σcos, the
cosine-weighted mean radiance, which estimates E/π for uniform directions (lab's derivation; SAMP multiplies back by π,
SAMP:242). **Lab**: follows the paper with the reference code's normalisation (Eq. 1 read with the mean; the Divergence
chapter says so).

### 4.5 Atlas (p6 §3, p7 Fig. 3, p15, §6.3; GH; C:569-573)

Irradiance 8×8 octahedral texels (R11G11B10F in §3; RGB10A2 in Table 2), distance and distance² 16×16 RG16F (p6);
all probes packed into one atlas per kind, one-pixel gutters for bilinear filtering, padding to 4×4 write boundaries
(Fig. 3). Octahedral mapping per Cigolle et al. 2014 (p6). 16² medium precision suffices thanks to the weights, where
earlier work used 128×128×6 cube maps (p15). Format study: 11-bit float ≈ 16-bit (§6.3 p21, Fig. 12). Reference code:
atlas size (S+2)·count + 2 per axis, probe texels start at +2 (C:569-573, SAMP:60-79), no 4×4 padding; default
irradiance format RGB16F (H, C:12-18); gutter copy shader and octahedral formulas not in the supplement. **Lab**:
Cigolle's octahedral encode (standard formula, cited to Cigolle 2014 once fetched), gutters copied from the opposite
edge as the octahedral fold requires (lab's), Rgba16Float (WGSL has no writable R11G11B10F storage; lab's).

### 4.6 Irradiance query (p12–15 §5.2, Fig. 6, Fig. 7; SAMP:83-242) — core equation

Stated: from the 8-probe cage, weights per probe from its position and direction (p13): (1) soft backface cull,
falling off as n·dir → 0; (2) perceptual weighting of very low irradiance (< 5% of the range) by a decreasing curve;
(3) mean- and variance-biased Chebyshev interpolants as in VSM; (4) shading point offset by a bias proportional to the
normal and the direction to the probes (text, p14) / the camera-view vector (Fig. 6 caption, p13); (5) trilinear
weights; epsilons guard the normalisation (p15). Irradiance modulated by albedo for diffuse outgoing light (p13);
optional SSAO on camera pixels (p13).
Reference code, in order (SAMP):
- cage: base = clamp(floor((X − start)/step)), α = clamp((X − base pos)/step, 0, 1) (SAMP:111-125, GH:126-130);
- bias: v = X − P + (n + 3ω_o)·0.25, ω_o toward the viewer (camera or probe) (SAMP:140); dir = −v/|v|;
- backface: w = ((max(1e-4, (n·normalize(P − X) + 1)/2))² + 0.2), with the true unbiased direction to the probe (SAMP:160-171);
  the plain clamped cosine is commented out (SAMP:167) because small details would lose every visible probe;
- Chebyshev: μ, m2 from the depth atlas in direction v; σ² = |μ² − m2|; c = σ²/(σ² + max(|v| − μ, 0)²); c ← c³; w ·= (|v| ≤ μ ? 1 : c) (SAMP:174-196); no variance or Chebyshev bias (declared, unused: H, C:261-262);
- floor w ≥ 1e-6 (SAMP:199); crush: w < 0.2 → w³/0.04 (SAMP:214-217) — on the **weight**, not on irradiance;
- trilinear: w ·= Π (off ? α : 1−α) (SAMP:147, 220);
- irradiance fetched in direction n, blended in sqrt space when LINEAR_BLENDING is 0 (SAMP:226-239);
- E = (Σ w√E_p / Σ w)², × 0.85, × π/2 (SAMP:234-242).
**Lab**: follows this order; each weight is a toggle (Fig. 7's progression: classic, + backface, + visibility,
+ bias), the crush and sqrt blend toggles too.

### 4.7 Multiple bounces (p15 §5.3)

Recursive across frames: surfels read last frame's probes, so each frame adds a bounce; lag in static views; could
collect per-bounce results instead (p15). Reference code: `singleBounce` turns it off (C:469). **Lab**: a bounce
toggle (Fig. 4's direct / one bounce / multi-bounce).

### 4.8 Results the story rebuilds (§6)

Probe count vs resolution (Figs. 9–11, p17–19): count matters more. Formats (Fig. 12, p20). Path-traced reference
(Fig. 13, p21). Grid rotation/translation robustness (Fig. 14, p22). Moving occluders (Fig. 15), time of day
(Fig. 16). Weight ablation (Fig. 7, Fig. 8: no visibility / low-res raycast visibility / variance visibility, p16).
Ray throughput and pass costs (Tables 1–2, p19): measured in the lab's performance panel instead.

## 5. Where the lab differs or chooses

- The scene: a closed room lit through one opening (Fig. 7's setup), the teapot inside; the lab's sun and sky.
- Hardware ray queries for probe rays (the paper: OptiX/DXR or probe marching, p6).
- Rgba16Float atlases (§4.5); gutters by the octahedral fold.
- Eq. 1 with the reference code's normalisation by Σw; threshold 1e-6 as the code, 0.001 noted.
- §5.2 weights as the reference code orders them; the paper's "5% of irradiance" crush and "mean- and variance-biased"
  Chebyshev are told as the text says and shown as the code does (Divergence chapter).
- No glossy ray tracing (§6's mirror rays and blur are outside the paper's contributions, p15); no SSAO.
- Path-traced reference: the lab has no path tracer (experiments' references re-run the same pipeline,
  `lab/src/experiment.rs`); the package adds its own accumulated path-traced pass (diffuse bounces with the same
  `traceScene` and direct light) as the Experimentation chapter's reference.

What the lab offers (survey 2026-12-06, to verify in Phase 4):
- Probe rays: `traceScene(ro, rd, tMax, skip) -> SceneHit{t, object, normal}` (packages/render_lab/shaders/common.wgsl
  ~408, software, closest hit with normal) — or a hardware closest-hit loop of the package's own (rays.wgsl has only
  an any-hit `sceneRayClear`). Hit shading: `shadeSurface(p, n, object)` = albedo·(direct + indirect)/π + emissive,
  `indirectIrradiance(n)` the flat ambient DDGI replaces (common.wgsl ~545-551).
- Program images (2d / 2d-array / 3d) persist across frames: the probe atlases and the ray buffer
  (`lab/src/shading_file.rs`); GPU image kinds show an atlas as an inset (`lab/src/views.rs`).
- No octahedral, Fibonacci, atlas, or probe-grid helpers in the lab: all in the package.
- Scenes: the study room has no ceiling or front wall and its planes do not occlude; the leak scene is a new closed
  room built of thin boxes with one door (Fig. 7's setup), the teapot inside.

## Open questions

1. Donnelly & Lauritzen 2006: resolved, the user supplied the paper (2026-12-06); cited at source.
2. Not in the supplement: `octahedral.glsl`, the gutter copy, the deferred shade, `LINEAR_BLENDING`'s value, the
   camera-pass call, and where the 0.5 in E·π/2 is balanced. The story says "not in the reference code" for any of
   them it touches; the lab's choices are listed above.
3. The supplement's ray G-buffer is allocated probes×rays while the ray textures are rays×probes (C:343-348 vs
   C:543): an inconsistency in the published code; the lab uses one layout.
