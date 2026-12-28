# Interaction review: what the viewer can explore (2026-12-24, re-verified 2026-12-28)

Scope: the ten demonstrations, the 94 dock values (`render-lab --package godot_sdfgi values`), the five
script actions/click handlers (`actions`: `pickFieldCell`, `pickMapTexel`, `scene`, `toggleByteRead`,
`jumpFlood`), the images (`images`: `distanceField`, `floodSeeds`, `probeMap`, points `field.worked`,
`field.seed`), and how the story uses them.

The 2026-11-10 interaction review left no file. Its recorded changes were checked in this pass:
`teapotGiMode` (Static/Dynamic/Disabled; modes 1 and 2 look the same for SDFGI, as `GeometryInstance3D`'s
doc says), the distance-field slice click (`pickFieldCell`, 34 × 34 cells, worked cell outlined in the slice
and linked in 3D), the maps-inset click (`pickMapTexel`, 24 px a texel, a border texel picks nothing), the
byte-chart toggle (`toggleByteRead`), the light demo's scene click (`scene` picks the floor cell), and the
footer/README/frame listing wording. All exist in the current code (`script/logic.lam`, `demos.rs`,
`values.rs`, `shaders/`); the round trips are asserted by the selftest (`selftest.rs:53-58`:
`check_map_clicks`, `check_field_clicks`, `check_floor_clicks`, `check_byte_toggle`).

## Built interactions

| View | Interaction | What the viewer does | What it shows (the claim it makes tangible) | Value or handler it needs | Cost |
|---|---|---|---|---|---|
| Cascades (c2, c9-scroll, c11) | dock sliders + `cameraX` | walks the camera; the cascade boxes jump in 8-cell steps and the dirty slab appears | a jump follows the camera and only the new slab is dirty | `cameraX`, `cameraJump`, `cascadesShown`, `yScale`, `minCellSize`, `probes`, `probeRow`, `scrollView` | built |
| Regions (c3) | dock + `lightBake`, `extraLight`, `lightX/Z/Height` | moves the cull light and switches its bake mode; reads `static pass gets` / `lights stored under` | the static cull lists lights by cascade and the static pass reads slots by position (the F2 bug) | same values; `extraLight`, `lightBake`, `lightX`, `lightHeight`, `lightZ` | built (light marker too small: see below) |
| Voxels (c4, c3-gimode, c5-cells) | dock | cuts the grid at a height, shows the facing texture, emission chart and word, hides the teapot's voxels (GI mode), steps voxel passes | a fragment's depth chooses its voxel; 1+15 bits of albedo; six facing bits; a shared-exponent word; surface-only shells | `voxels`, `voxelPasses`, `voxelFacing`, `cutHeight`, `albedoLevels`, `emissionChart`, `emissionLevel`, `teapotGiMode`, `sliceHeight` | built |
| Field (c5, c10-cascade) | dock + **click the distance-field slice** (`pickFieldCell`) + **click the byte chart** (`toggleByteRead`) | picks a cell of the slice (the worked cell is outlined and linked to 3D) and switches the chart between the stored byte and byte − 1; steps the jump flood | the byte is 0 for solid / 1 + distance; a read subtracts one and crosses zero at the surface; seeds are passed by the flood; the full-size pass fixes off-by-one seeds | `fieldX`, `fieldZ`, `slice`, `floodStep`, `floodNeighbours`, `neighbourFlags`, `byteProfile`, `byteRead`, `byteCurve`, `fieldMarch`, `fieldSteps`, `sweep`-linked `cellX/Z` | built; selftest round trips |
| Occlusion (c6) | dock | grows the visibility shells, shows the probe's 4-bit classes and the packed data | visibility is averaged layer by layer from the probe; solid cells are zero in the fill; the screen pass reads it only with use occlusion on | `occlusionShell`, `cubeProbes`, `slice` | built |
| Light (c7, c11-light) | dock + **click the scene** (`scene`) | moves the omni light, picks a floor cell as the worked cell, steps the shadow ray, switches the bounce, scrolls a static light three times | the falloff (chart), the squashed distance, the shadow march, per-face light and neighbour copy, the static-light re-add (F1), the bounce | `extraLight`, `lightX/Z/Height`, `cellX`, `cellZ`, `shadowRay`, `shadowSteps`, `falloffChart`, `squashedLight`, `cellLight`, `lightPhase`, `scrolls`, `bounceFeedback`, `faceLight`, `faceWeights`, `neighbourFlags` | built; selftest floor clicks |
| Probes (c8, c11-probes) | dock | sweeps the rays' frames, SH glyph, the march steps, the history chart | eight rays a frame point into one half, alternate; the march and the hit; the 30-frame ring and its linear response | `probeRays`, `rayFrames`, `raySteps`, `frames`, `historyChart`, `hitNormals`, `shGlyph`, `giRayCount`, `giFramesToConverge`, `giProbeBias`, `giReadSkyLight` | built; readout live-data limit below |
| Maps (c9, c11-screen) | dock + **click the maps inset** (`pickMapTexel`) | picks a texel of either 8 × 8 map; the marker appears in both maps and a direction arrow at the probe; shows border, gain, texel shift, scroll history | two 6 × 6 octahedral maps per probe; border copies; 4/π gain; half-texel shift; histories follow a scroll, parent seeding | `mapTexel`, `probeMaps`, `gainFix`, `uniformSky`, `sdfgiEnergy`, `frames`, `rayFrames`, `probeRays` | built; selftest map clicks |
| Pixel (c10) | dock | moves the pixel on the wall, sweeps the cascade blend and roughness, switches specular, compose and energy | the finest cascade, eight probes weighted by distance and facing; irradiance/radiance blend; the screen pass's light and reflection | `pixelY`, `pixelZ`, `pixelProbes`, `sphereRoughness`, `spherePixel`, `blendPoint`, `sdfgiMix`, `sdfgiEnergy`, `fogHeight` | built |
| Fog / room (c10-fog, c10-compose, c11) | dock | raises the fog height, switches SDFGI on/off, sets energy and exposure | fog reads the flat average probes at the wrong height; the opaque pass takes the screen pass's ambient; SDFGI's light on and off | `fogHeight`, `sdfgiMix`, `sdfgiEnergy`, `normalBias`, `exposure` | built |
| Field / flood seeds images | `distanceField`, `floodSeeds` images and `field.worked`, `field.seed` points | story insets; the viewer sees the same cells the click picks | the slice and the seeds the flood changed | image keys in the storyboard | built |
| Jump flood | `jumpFlood(from, seconds)` action | a script can step the flood from a chosen step, one step every `seconds` | the schedule as a timed run | `jumpFlood` | built; the storyboard uses `floodStep` for exact frames |

## Rows not built, with reasons

| View | Interaction | What it would show | Value or handler it would need | Cost | Answer |
|---|---|---|---|---|---|
| Light demo (c3-lights, c7) | move the cull light's marker in the scene and see it at the regions camera | where the static light stands relative to the cascade slabs | larger marker / label in `demos.rs` `regions()` | low | not built: the marker is 0.1 m and invisible at the 30–120 m framing; the readout shows the effect (`static pass gets [] → [(0,1)]`). Demo change for follow-up; recorded in the ledger (cold-viewer v3, interaction n) |
| Probes (c8) | pick another probe, or see the parent cascade's probes when a scroll seeds new ones | which probes keep history and which are seeded | probe selector / drawing cascade 1's probes (`demos.rs:215` draws cascade 0 only) | medium | not built: the followed probe is fixed across c8/c9 so the story stays linked; `probeRow` and the readouts explore the same probe; drawing parent probes is a follow-up (cold-viewer v10) |
| Voxels (c4) | click a voxel in the 3D room to make it the worked voxel | the picked cell's bit fields and its slots in the slice/field | 3D cell pick handler; `cellX/cellZ` exists for the light demo only | medium | not built: the worked voxel is the same cell in c4, c5 and c7 (top of the sphere, cell 58,57,61), chosen by `worked_voxel`; a 3D picker is a follow-up |
| Field (c5) | click the wall to choose the field slice's cell in 3D | the worked cell in the room, not only in the slice inset | sync the slice click with a 3D pick | medium | not built: the slice inset click sets `fieldX/fieldZ`, the slice outlines the cell and the 3D cell is linked; a 3D click is a follow-up |
| Probes (c8) | have the readout follow a non-default world | the irradiance numbers matching a `giReadSkyLight`/`giRayCount`/`giFramesToConverge`/`giProbeBias`/`giBounceFeedback` change | converge a readout world per settings (the scene already converges one in `scene_data`, `mod.rs:271-300`) | medium | not built: the probe readout uses the default converged world (`demos.rs:145-147`); the scene's maps follow the settings, while the readout's `rays a frame` and `frames` rows do follow the state. Follow-up (interaction n) |

## Checks

The selftest (`selftest --package godot_sdfgi --timeline <en timeline> --report …`) asserts the click round
trips (`check_map_clicks`, `check_field_clicks`, `check_floor_clicks`, `check_byte_toggle`) and the
demonstrations' derivation checks; see the 2026-12-24/28 run recorded in the guide (`AGENTS.md`). No
interaction was removed; the only interaction-related changes this pass are in `demos.rs` (the region cull
light's range and the `c3-finding` walk), which keep every existing value and handler.
