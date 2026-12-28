# Interaction review (Phase 7, on the storyboard as built)

Reviewer: a separate pass of the story agent itself, 2026-12-24; no fresh subagent was available (`list_agents`:
all eight slots held by the eight story agents; delegation depth for this session is 0). The pass followed
`references/demonstrations.md`, "The interaction review": it read `story/demonstrations.md`, the lab's values
(`render-lab --package o3de_lighting values`), click handlers and actions (`actions`), images (`images`), clips
(`clips`), the scripts (`script/*.lam`), the manifests' demonstrations (`demos/*.toml`), and the prepared
timeline's image/click keys and stills (102 beats; see `cold-viewer.md` for the still set). It looked for what a
viewer can try, what works, what is missing, and what not to build.

## What a viewer can already try (per chapter, as built)

| Chapter | Views and elements | Interactions as built |
|---|---|---|
| 1 | room, five targets, depth, stencil, normal, albedo, F0, frame graph | scene click inspects any surface point (P, ringed in every screen view); **pixel clicks on the screen-shaped insets fixed in this pass** (I1); `forwardStage`, `viewMode`, `labels`, `sunLux`, exposures, `specularF0Factor`, `sphereOcclusion`, `sphereClearCoat`, `teapotModel`; `c1-alt-mobile`'s numbered lights with `lightCap`, `lightNumbers`; `c1-pipeline`'s `viewModeResolveDifference`; free camera |
| 2 | tile grid (counts), depth bins, 16×16 tile pixels, 32-slice mask, 32-bit mask, tile box, light list, 24 extra lights | zoomed tile view click (`pickTilePixel`); light-list click (`pickListSlot`); scene click picks the tile; `cullTile`, `tilePixelsRead` (tile prepare pixel by pixel), `cullTested` (the culling light by light), `extraLights`, `extraLightRadius`, `extraLightMotion`, `lightMarkers`, `cullTile`; the `culling` demo's split view; `quadLight`/`quadWarp`; `lightType`, `sphereLightBulb`, `attenuationRadius`, `lightIntensity` |
| 3 | surface struct readout, albedo/F0 views, sphere metallic/roughness, occlusion maps, emission, decals | every material input in the dock (`sphereMetallic`, `sphereRoughness`, `specularF0Factor`, `sphereOcclusion`, `diffuseOcclusionFactor`, `specularOcclusionFactor`, `specularAA`, `emissiveEv100`, `teapotMetallic`, `teapotRoughness`, `floorRoughness`, …); decal values (`decalOpacity`, `decalNormalOpacity`, `decalAngleAttenuation`, `decalSplatSortKey`, `decalTilt`, `decalTurn`, `decalBoxes`) in the `decals` demo; the `surface` demo's Play clip |
| 4 | N/L/V/H vectors, D lobe, D/G/F/diffuse views, light orbit, LUT, multiscatter toggle, models | `vectors`, `vectorsShown`, `lobe`, `lightPosition`, `lightIntensity`, `sphereClearCoat`, `clearCoatRoughness`, `clearCoatFactor`, `multiscatter`, `specularAA`, `diffuseModel`, `sphereMetallic`, `sphereRoughness`, `brdfLut` view with its ring; the `surface`/`ibl` Play clips; free camera |
| 5 | cascade map slices, split planes, spheres/boxes, shadow buffer, shadow atlas, local-light frusta | `shadowFar`, `cascadeSplitRatio`, `cascadeCount` (as `cascadesShown`), `cascades`, `cascadeSpheres`, `cascadeBoxes`, `cascadeColors`, `cascadeSelect`; `normalShadowBias`, `shadowBias`, `shadowBlur`, `shadowBlurStrength`, `shadowBlurSharpness`; `atlasMaps`, `pointFrusta`, `atlasPick` (scene click on the illustrated atlas); `sunYaw`, `sunPitch`, `sunLux`, free camera |
| 6 | cubemap crosses and mips, probe boxes, probe cubemap, probe blend weights, split sum | `cubeMip`, `probeParallax`, `probeInnerScale`, `probeExposure`, `probes`, `probeBoxes`, `probeShown`, `probeCubemapMip`, `probeBakeFaces`, `probeBall`, `probeBallMip`, `probeCage`, `drawdiff`-style weights via `viewModeProbeWeight`; scene click; `iblExposure`, `skyboxExposure` |
| 7 | SSAO stages, 52 samples, radius, strength, blur and upsample, modulation of diffuse | `ssao`, `ssaoStrength`, `ssaoRadius`, `ssaoBlur`, `ssaoBlurConstFalloff`, `ssaoBlurDepthThreshold`, `ssaoBlurDepthStrength`, `ssaoSamples`; **pixel clicks on the SSAO stage and shadow-buffer insets fixed in this pass** (I1); the `ssao` demo |
| 8 | transmission modes, thickness from the cascade, leaf normals, SSS profile and scale | `teapotTransmission`, `transmissionThickness`, `transmissionPower`, `transmissionDistortion`, `transmissionAttenuation`, `transmissionScale`, `transmissionNdLBias`, `transmissionDistanceAttenuation`; `leafNormals`; `sssProfile`, `sssScale`; `shadowFar`, `normalShadowBias`, `sunYaw`, `sunPitch` |
| 9 | terrain views, clipmaps, normal error, detail range, hair lobes | `terrainO3deNormal`, `clipmapRings`, `detailRange`, `hairLobes`, `hairCuticleTilt`, `hairRoughness`, `hairLight`; sun and exposures; the `terrain` demo |
| 10 | frame diagram, the traced pixel | the same values, readouts and views as the chapters it recaps; free camera |

The viewer's dock exposes all of these; the video hides the dock (`panelHidden`) except where a readout is shown,
so every frame is reproducible from the dock.

## Findings and their answers

Ranked by how much each would help a viewer understand the mechanism. Each is a ledger row (see `notes.md`).

| # | View | Interaction | What the viewer does | What it shows (the claim made tangible) | Value or handler it needs | Cost | Answer |
|---|---|---|---|---|---|---|---|
| I1 | screen-shaped insets: five targets, depth, stencil, normal, albedo, F0, SSAO half-depth, shadow buffer, SSAO stages, tile bins | pixel picking | Click any pixel of any of these views | That pixel's surface point becomes P, ringed in every view of the same screen layout and inspected in the scene; the readout decodes its values | `pickPixel` (already in `picks.lam`, unused); `imageClickPickPixel` on the insets | small | **built**: `chainTarget` in `video/story.lam` now sets `imageClickPickPixel` (so all 22 chainTarget cues), and the cues making `bins`, `sb`, `raw`, `blur`, `up` set it too. Verified by the timeline check (handler accepted) and a still; the handler's own round trip is the selftest's pick check. |
| I2 | cascade map inset (`cascadeMap`, 4 slices) in c5-why, c5-cascades, c8-thickness | click a texel | Click a texel of a cascade slice | That texel's world point becomes P, its cascade selected, so the depth stored there is read from the readout | a new `cascadeMapAt` handler + selftest round trip | medium | **not built**: needs a new handler (inverse projection from the slice's light space to the world) and its selftest round trip, beyond this validation pass. The relation is still explorable: `shadowFar`, `sunYaw`, `sunPitch`, camera distance and the `cascadeMap` row at P's ring read the same depths; recorded in `notes.md` as kept. |
| I3 | BRDF look-up texture (`brdfLut`) in c4-lut, c6-splitsum | click a texel | Click a texel of A or B | The sphere probe point takes that texel's (N·V, roughness), so the lobe and highlight follow the LUT | a handler setting `specularF0Factor`/`sphereRoughness` from the click's texel; selftest round trip | medium | **not built**: the same two values are dock sliders (`sphereRoughness`, `specularF0Factor`) the story sweeps; the view rings P's texel and the readout gives its values. Noted as a gap; recorded kept. |
| I4 | cubemap crosses (`cubemap`) in c6-two/specular/splitsum/probe | click a texel | Click a direction on the cross | The inspected lookup direction (or the probe's reflection) points there and the readout reads that texel | a direction-from-texel handler + selftest round trip | medium | **not built**: the story sets the direction by moving P or the light and reads the ring; a missed click would misplace the direction. Recorded kept. |
| I5 | probe cage (`probeCage`) and probe boxes in c6-probe, c6-blend | click a probe | Click one of the eight probes around P | That probe's box and cubemap are shown, and its weight read | a `probePick` value + handler + round trip | medium | **not built**: `probeCage` and `probeShown` are dock values and the story uses them; a click on a probe is a nice-to-have. Recorded kept. |
| I6 | light list inset (`lightList`) | click a bin row | Click a row below the tile's list | That remapped bin's list is read for P (i.e., P moves to that bin's depth) | extend `pickListSlot` to rows ≥ 2, mapping the row to a bin and a pixel in it | small–medium | **not built**: the remapped rows repeat the tile list's entries; only the two rows (tile list and first bin) are picked by design (`picks.lam`), and `pickTilePixel` + the scene click cover the bin choice. Recorded kept. |
| I7 | tile's 32 slices overlay (`cullTile`) in c2-mask, c2-cull, c2-tile | click a slice | Click one of the 32 slice boxes | The lights that touch that slice are listed (the mask bit's meaning) | a slice pick + selftest check | medium | **not built**: `tilePixelsRead` and `cullTested` already step the tile prepare and culling, and the `tilePixels` zoomed view picks pixels; recorded kept. |
| I8 | split-view left pane in c2-why, c2-recap, c2-list, c2-iterate, c2-findings | click the left view | Click a tile in the left (counts) view | The tile's list, and P within it | the lab's pane click routing | lab | out of scope (the click is the lab's to route to the left pane's view; `pickTilePixel` and the scene click cover tile picking). Recorded kept. |
| I9 | illustrated atlas on the back wall in c5-local | click a map | Click one of the six frusta's maps | Its slice/frustum is highlighted in the scene | `atlasPick` (built) | — | **already works**: `scene` click's `_atlasPick` maps the click to the map (selftest round trip), and the atlas labels name the slices. |
| I10 | the hair lobes and SSS chart are illustrations, not live data | move the sliders | `hairCuticleTilt`, `hairRoughness`, `hairLight`, `sssScale` | The lobe means/widths and the diffusion profiles change at once | — | — | **works as built**: the values drive the illustrations (the lab draws no strands and runs no SSS pass, stated in the narration). |

## Rows answered by the storyboard and the dock (no new interaction needed)

- **Reach**: every value the narration names that a viewer would reach for is a dock value (the lists above);
  the picks are one click on the scene, on a view, on the tile view or on the list.
- **Live data**: SSAO, shadow buffer, tile grid, light list, probe weights and the screen targets all read the
  chain's own frame; the `tilePixelsRead`/`cullTested` steps are values the story sweeps, and the `ssaoSamples`
  and `atlasMaps`/`pointFrusta` illustrations are driven by values.
- **Cause and effect**: the comparison the story leans on (forward only → sky → reflections → AO → merged;
  ssao on/off; multiscatter on/off; compensation option vs material property; probe inner scale; cascade ratio;
  SSS factor/quality; terrain O3DE normals vs exact) is each a dock value or a `forwardStage`/`viewMode` choice.
- **Restraint**: no extra controls were added; no proposal would add controls without adding understanding.

## Built in this pass

`video/story.lam`: `chainTarget` adds `imageClickPickPixel`; `video/storyboard.lam`: `imageClickPickPixel` on the
`bins`, `sb`, `raw`, `blur`, `up` insets (the `chainTarget` helper covers the rest). The timeline check passes
and the handler list is the same (`clips`/`actions`: `pickPixel`, `pickTilePixel`, `pickListSlot`, scene); no
selftest change was needed (the handler's pick round trip is already checked; only its attachment changed).
