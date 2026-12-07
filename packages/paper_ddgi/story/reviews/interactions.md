# DDGI: interaction review (Phase 3, step 9)

Reviewed from offscreen stills (`home --snapshot … --page viewer:<demo>`, 16 live frames each) on 2026-12-06.

| Demo | What it shows | Interaction | Verdict |
|---|---|---|---|
| `room` | the room lit by sun and probes, walls cut away | click a surface: X and its normal (`ddgiPoint*`, `ddgiNormal*`) | works; indirect light is faint beside the sun's patch (tone mapping), acceptable |
| `reference` | the lab's path-traced reference | averages while still; any change restarts | works; 16 frames are noisy, recordings warm up 160 frames, the live view keeps averaging |
| `probes` | classic probes (backface, visibility, crush off), the grid as spheres | click a sphere: follow that probe (`ddgiProbe`) | works after the probe-hit sentinel fix |
| `rays` | the followed probe's rays to their surfels, the surfel image (row outlined) | `ddgiRays`, `ddgiSeed`, click a probe | works; ray colours scaled to the brightest ray so every line shows |
| `update` | Eq. 1 on texel (`ddgiTexelX/Y`): arrow, rays weighted, readout (before derived from Eq. 1, mean, α, now), texel outlined in the atlas | texel sliders, `ddgiHysteresis` | works; the readout's before is derived, labelled so |
| `atlas` | both atlases, the followed probe's tile outlined and linked | `ddgiDistanceShow` (μ, E[d²], σ) | works |
| `octahedral` | sphere → octahedron → square (`ddgiUnfold`), the texel's direction as a dot | unfold slider, texel sliders | works; the map's pole is world +z, so the square faces the default camera |
| `weights` | X, its normal, the biased test point, the eight cage probes linked by share; readout backface × visibility × trilinear → share | click a surface; weight toggles; `ddgiBias` | works; a probe the teapot hides shows visibility 0 |
| `chebyshev` | math canvas: a texel's distances, μ, σ, receiver t, the bound, its cube, the true share | `ddgiChebyshevT` | works; within the script budget at 120 samples |
| `bounces` | one bounce (`ddgiMultiBounce` 0) | toggle | values only |
| `divergence` | the room with the paper/code choices as toggles (`ddgiSqrtBlend`, `ddgiCrush`, backface) | toggles | values only; the Divergence chapter's cues set them |

Open (Phase 6): an image click handler on the atlas insets (pick a probe and texel there); the rays' surfel discs
sized in metres; the reference's noise in short stills.
