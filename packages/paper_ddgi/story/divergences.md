# DDGI: the reference code against the paper's text

The authors' code here is the paper's own supplement (`supplement.zip`, SHA-256 `51cbd6ba…2a46`; p29), which §5 names
as the reference for exact details (p11). Rows compare the text (page, section, equation) with that code (file:line;
file names as in `research.md` §4). The lab follows the text where it is specific and the reference code where the
text leaves a gap, and the story says which.

| Step | The paper | The code | Verdict | What the difference changes | Evidence |
|---|---|---|---|---|---|
| Probe grid | axis-uniform grid, power-of-two counts per axis, per-axis spacing (p8 §4.1) | counts' product must be a power of two (C:275); auto-fit to scene bounds (C:90-138) | matches (+ placement heuristics) | nothing computed | C:275, C:280-290 |
| Ray directions | stochastically rotated Fibonacci spiral (p9 §4.2) | spherical Fibonacci, one random rotation per frame shared by every probe (GEN:42-55, C:388) | matches; detail | all probes sample the same rotated set each frame | GEN:42-55, C:388 |
| Rotation distribution | "stochastically-rotated" (p9) | axis uniform on the sphere, angle uniform in [0, 2π) (C:388) | detail | not uniform over rotations (a uniform rotation's angle has density ∝ 1 − cos θ); every frame still rotates the whole set (lab's derivation) | C:388 |
| Ray start | origin at the probe centre (p9) | t_min 0.08 (GEN:101) | extra in code | ignores hits within 8 cm | GEN:101 |
| Surfel shading | same routine as pixels; no AO (p10, p13); glossy folded into matte (p16) | AO off (C:428), glossy-to-matte flag (C:435); 0.85 energy factor on sampled indirect (C:7-10, SAMP:240) | matches; extra factor | the 0.85 damps every recursive bounce | C:428-445, SAMP:240 |
| Eq. 1 sum | lerp(old, Σ max(0,ω·r)·L, α) — a raw sum (p10 Eq. 1) | Σ w·L / Σ w, a weighted mean (UPD:103-117) | **diverges** | Eq. 1 read literally scales with n and with the cosine sum; the code stores a mean that is independent of n | UPD:96-117 |
| Ray radiance | — | × 0.95 (UPD:70-77) | extra in code | 5% energy loss per update | UPD:70-77 |
| Eq. 1's lerp weight | text: new results blended in "at a rate of 1 − α" (p10); Eq. 1: lerp(old, new, hysteresis) puts α on the new value | stored = α·old + (1−α)·new (UPD:116, C:493) | the equation contradicts its own text; code = text | read literally, Eq. 1 would keep only 2–15% of the old value per frame | p10, UPD:116 |
| Hysteresis | α 0.85–0.98 (p10) | 0.98 default; 0 on the first frame (H, C:499) | matches; extra (first frame) | first frame fills the probe at once | C:499 |
| Update threshold | texels weighted below 0.001 not updated (p11) | rays with w < 1e-6 skipped; texel kept if Σw ≤ 1e-6 (UPD:43, 100, 114) | **diverges** | the depth lobe (power 50) keeps more distant rays in the code | UPD:43-117 |
| Depth sharpening | cosine-power lobe (p10-11) | power 50 (H, UPD:98) | matches (value from code) | — | UPD:98 |
| Distance | distance and distance² relative to the probe (p10) | hit pushed 1 cm along its normal; clamped to 1.5 × length(box / probe counts); misses at the clamp (UPD:84-91, C:164-166) | extra in code | bounded moments; misses read as far | UPD:84-91 |
| Texel formats | irradiance R11G11B10F 8², depth RG16F 16² (p6); RGB10A2 in Table 2 (p19) | irradiance RGB16F by default (H, C:12-18), depth RG16F 16² | diverges (default) | precision only (§6.3 says 11-bit ≈ 16-bit) | C:12-23 |
| Atlas padding | gutters + padding to 4×4 write boundaries (p7 Fig. 3) | (S+2)·count + 2, no 4×4 padding (C:569-573) | diverges | layout only | C:569-573 |
| Backface weight | soft threshold falling off as n·dir → 0 (p13) | ((n·d + 1)/2)² + 0.2, never below 0.2 (SAMP:160-171); clamped cosine commented out (SAMP:167) | **diverges** | probes behind the surface keep weight 0.2: not culled | SAMP:160-171 |
| Low-irradiance weighting | reduce very low irradiance (< 5% of range) by a decreasing curve (p14) | crush low **weights**: w < 0.2 → w³/0.04 (SAMP:214-217) | **diverges** | acts on visibility × backface, not on the irradiance's value | SAMP:214-217 |
| Chebyshev | mean- and variance-biased (p14) | σ² = \|μ² − m2\|, c = σ²/(σ² + max(d−μ,0)²), then c³; no bias (SAMP:174-196); bias parameters declared, unused (H, C:261-262) | **diverges** | sharper visibility (the cube); no bias | SAMP:174-196 |
| Shading-point bias | proportional to the normal and the direction to the probes (text p14) / normal and camera-view vector (Fig. 6 caption p13) | (n + 3·ω_o)·0.25, ω_o toward the viewer (SAMP:140) | text and figure disagree; code = figure | moves the test point toward the viewer | SAMP:140 |
| Trilinear | standard trilinear (p14) | applied after the crush (SAMP:214-220) | matches; order from code | — | SAMP:214-220 |
| Blend space | — | blended in sqrt space when LINEAR_BLENDING is 0, squared back (SAMP:226-239) | extra in code | softer transitions between probes | SAMP:226-239 |
| Output scale | irradiance × albedo (p13) | × 0.85 × π/2 (SAMP:240-242); the 0.5's counterpart is not in the supplement | extra in code | overall brightness | SAMP:240-242 |
| Bounces | across frames from last frame's probes (p15 §5.3) | last frame's atlas, or none with `singleBounce` (C:436, C:469) | matches | — | C:436-469 |
| Adaptive updates | all probes every frame (p9, p16) | all probes every frame | matches | — | C:309-319 |
