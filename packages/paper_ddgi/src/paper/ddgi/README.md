# DDGI (Majercik et al. 2019)

English | [简体中文](README.zh-CN.md)

The method of "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields" (Majercik, Guertin,
Nowrouzezahrai, and McGuire, JCGT 8(2), 2019), implemented from the paper's text as WGSL program passes
(`shaders/ddgi_passes.wgsl`, `shaders/ddgi_shading.wgsl`) and mirrored on the CPU (`cpu.rs`). Where the text gives no
formula or value, the choice is the lab's own, and is said to be. The research and the story's plan are in
`../../../story/`; every claim cites the paper by section, page, and equation or figure, through `source-index.json`,
written by `source_index.py` (`DDGI_PAPER_PDF`, or asked).

## The passes

In the paper's order (§4, p8; gpu.rs): each probe of the grid traces n rays on a spherical Fibonacci spiral turned by
one random rotation a frame (`ddgiTrace`); each ray's surfel is shaded with the sun and last frame's probes
(`ddgiShade`); each irradiance texel blends in the cosine-weighted mean of its rays at the rate 1 − α (Eq. 1,
`ddgiUpdateIrradiance`), and each distance texel the mean and mean square of the rays' distances under a cosine-power
lobe (`ddgiUpdateDistance`); the tiles' gutters are copied from the edges the octahedron continues across
(`ddgiGuttersIrradiance`, `ddgiGuttersDistance`). The scene pass reads the eight probes of each pixel's cage, weighted
by the backface, Chebyshev visibility, and trilinear weights from a test point moved off the surface, its very low
irradiance reduced (§5.2). The
pick pass evaluates the query at the demonstrations' point X, and `ddgiReference` path traces the room as the
reference.

## Demonstrations

`room` (the method in the closed room), `reference` (the lab's path tracer, averaged while nothing changes), `probes`
(classic irradiance probes: the trilinear weight alone), `rays` (one probe's rays and surfels, the ray image),
`update` (Eq. 1 on one texel, its readout), `atlas` (both atlases, the worked probe's tiles outlined), `octahedral`
(the sphere unfolded onto the square), `weights` (the eight weights at X), `bounces` (one bounce against many),
`chebyshev` (the one-tailed Chebyshev test on the math canvas,
`script/chebyshev.lam`). A click on a probe sphere picks the probe; a click on the scene picks X.
`experiments/weights.toml` measures classic probes, each weight, and fewer probes against the reference on the machine
that runs it.

## Simplified

Where the lab differs from the paper:

- The paper's scenes are replaced by the lab's closed room, lit by a sun through one door, with a teapot on its floor.
- The grid is 8 × 4 × 8 probes by default and at most 8 × 8 × 8, power-of-two counts per axis, filling the room 0.3 m in from its walls, floor, and ceiling (a point on those surfaces is just outside its cell, and the query clamps it to the nearest cell).
- The longest distance a probe keeps (a miss's distance) is 1.5 times the diagonal between neighbouring probes, the lab's choice: the paper gives none.
- Both atlases are stored as Rgba16Float; the paper names R11G11B10F for irradiance and RG16F for distances.
- A texel stores the cosine-weighted mean of its rays: the lab divides Eq. 1's sum by the weights' sum, which the equation as printed does not. Irradiance is π times that mean.
- Where the text describes a weight only in words, its form is the lab's: the backface weight is the clamped cosine max(0, n·d); the Chebyshev test takes a mean bias of 0.02 m and a least variance of 10⁻⁴ m²; a probe's irradiance below 5% of the display's white is scaled by its share of that 5%; the test point moves by (n + ω_o)·b/2 with b = 0.2 m; the distances' cosine power is 32.
- Irradiance texels skip rays weighted below 10⁻⁶ (the lab's epsilon); distance texels skip those below 0.001 (the text).
- Rays are traced in a compute pass against the room's objects by the lab's own scene tracer, not with hardware ray tracing.
- Probes that start from nothing with updates off (a frame drawn alone, say) are first baked for 150 frames under the baked sun; probes that have updated live freeze as they are.
- The reference is the lab's own path tracer: four bounces of cosine-sampled diffuse paths, averaged over frames while nothing changes. Its bounces may hit the object they leave.
- The sun's shadow rays skip the surface's own object, as the lab's scene shading does: the teapot casts no sun shadow on itself, in the DDGI image and in the reference alike.

## Verify

```sh
cargo run --release -- --package paper_ddgi selftest --report /tmp/ddgi.json
DDGI_PAPER_PDF=/path/to/paper.pdf python3 packages/paper_ddgi/src/paper/ddgi/source_index.py
python3 tools/video/build.py --package paper_ddgi --snapshots-only
```

