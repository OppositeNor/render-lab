# Demonstrations: how each structure is stored, shown, and explored

A working file (deleted when the story is finished). Phase 3 of the story: for every structure the outline
explains, how Godot stores it (research.md), how the lab shows it (mirroring that storage), on which subject, and
what a viewer can do with it. Values named here are dock values a story can set too.

## 1. How Godot stores it

From research.md (sections 0.2, A.2, A.3, C, E.5, F); every row a separate resource in Godot.

| Structure | Godot resource | Format | Size, layout | Written by | Read by |
|---|---|---|---|---|---|
| Depth | the depth buffer | D32 or D24 (device) | internal size | pre-pass | Hi-Z mip 0 (copy or downsample), resolve |
| Normal-roughness | `RB_TEX_NORMAL_ROUGHNESS` | R8G8B8A8_UNORM: rgb best-fit normal * 0.5 + 0.5, a roughness * 127/255 (1 - that for dynamic) | internal size | pre-pass (scene.glsl:3019-3028) | downsample, resolve |
| Half normal-roughness | `RB_NORMAL_ROUGHNESS` (SSR scope) | R8G8B8A8_UNORM, the winning texel copied unchanged | SSR size | downsample | trace, resolve |
| Depth pyramid | `RB_HIZ` | R32_SFLOAT, reversed-Z device depth, each texel the max (nearest) of its 2x2 (3 wide at odd sizes) parents | SSR size, mips until a side is 1 | downsample (mip 0), Hi-Z passes (mips 1+) | trace, resolve (mip 0) |
| Reflection colour | `RB_SSR` | R16G16B16A16_SFLOAT: rgb last-frame colour * validity, then / (1 + luma); a = validity | SSR size, same mip count | trace (mip 0), filter (mips 1+) | resolve |
| Blur level | `RB_MIP_LEVEL` | R8_UNORM, mip / 14 | SSR size, 1 mip | trace | resolve (half), forward shader (full) |
| Full-size result | `RB_FINAL` | R16G16B16A16_SFLOAT, linear (un-compressed), premultiplied by validity | internal size | resolve | forward shader |
| Last frame | `RB_LAST_FRAME` | R16G16B16A16_SFLOAT, HDR internal colour after transparents | half size (SSR only) | the copy at the end of the frame | trace |
| Last camera | `ssr_last_frame_projections`, `_transform` | CPU matrices | per view | `_process_ssr` | the reprojection matrix (UBO) |

Godot's own debug views: none for SSR (research G.4: no `VIEWPORT_DEBUG_DRAW_*` mode shows it). The normal buffer
has one (`VIEWPORT_DEBUG_DRAW_NORMAL_BUFFER`), the internal buffer another. So every SSR view in the lab is the
lab's, mirroring the resources above; the narration says so once (chapter 1) and each view's title names the
Godot resource and format.

## 2. Mirror the storage

- Each resource above is its own view, titled `<Godot name> · <format> · <size>`, side by side where the story
  compares them, the same picked pixel outlined in each: depth and normal-roughness (2 views); the pyramid (one view
  per level, or a level slider on one view, since a level is a mip of one resource); `RB_SSR` (a view with a level
  slider and the channel decoding: rgb un-compressed and divided by alpha, or alpha alone); `RB_MIP_LEVEL` (a ramp,
  the value times 14); `RB_FINAL`; last frame.
- Packed channels are decoded in one view, not split into separate resources: normal-roughness shows the normal
  (rgb) or the roughness (a, unfolded) by a channel switch, as one resource; `RB_SSR` shows colour or validity.
- The validity terms of chapter 5 are computed in one shader in Godot and stored only as their product (alpha). The
  lab shows each term as its own view of the trace's pixels, titled as the lab's decomposition (the shader's terms
  in order), not as Godot resources.
- Where the lab differs (research 0.4): the depth is the lab's multisampled depth resolved to one sample for the
  pyramid; the mip level may be R32F where R8 storage is not available; the lab's SSR size is its own. Each view's
  title carries the lab's format where it differs from Godot's.

## 3. Subject

The study room's SSR copy with a glossy floor (roughness a dock value, `floorRoughness`, 0 to 1, default 0.15) and
the teapot as the reflected object: its curved silhouette shows the resolve's edges, its shading shows the colour
coming from last frame. The picked pixel P sits on the floor in front of the teapot; Q sits on the floor near the
image edge, its ray leaving the screen. Close-ups fade the walls that hide the floor from a low camera
(`wallFade`). A glossy-wall toggle (`wallRoughness`) gives the facing-mirror loop of chapter 5; a teapot motion
(`teapotMotion`) gives the one-frame lag.

## 4. Interactions, view by view

As built on 2026-12-24 (after the Phase 7 interaction review): the click handlers are `scene` (the trace
demonstration's floor click; other readout demos take `pickX`/`pickY` from the dock), `pickLane` (the thread-group
inset), `pickFitLength` (the best-fit chart) and `pickFadeLength` (the fade chart). The other views' insets are
pictures, not click targets; a viewer changes their P with the dock's `pickX`/`pickY` (or, in the trace demo, by
clicking the floor). The gaps (inset clicks, the resolve taps) are in `story/reviews/notes.md` (n11, n23).

| View | Click or value | What it shows |
|---|---|---|
| The scene (3D) | in the trace demonstration, click the floor (`scene`, script/logic.lam); the other demos' readouts follow `pickX`/`pickY` from the dock | picks the pixel: `pickX`, `pickY` (SSR-target pixel); its ray drawn in 3D (start, bias, reflected direction, hit), its texel outlined in the trace inset, a link line from the inset's outline to the 3D point |
| Depth / normal-roughness | `pickX`, `pickY` (dock); the insets are not clickable | the four bytes at P decoded (normal, roughness, dynamic flag), with the `depth`/`nr` insets and the unproject/mirror values |
| Pyramid | `hizLevel` 0..N-1, `fieldShow/Morph/Level/Turn/Tilt`; `pickX`/`pickY` from the dock | the level, the height field's columns at that level, P's cell lit; the Hi-Z GPU inset (`hizGpu`) is declared but covered by the field (n10) |
| Trace stepper | `traceStep` 0..(the picked ray's iteration count, in fifths); `ssrMaxSteps`, `startStep`, `pushTilt` | the ray at that step: its cell on its level (outlined on the Hi-Z inset), `t`, the cell's depth against the ray's, hit or miss, the level graph so far; the 3D ray up to `t`; the cross-section (`profileShow`) and the height field (`fieldShow`) |
| Lanes | the picked pixel's 8x8 group; click a lane (`pickLane`) | 64 bars of iteration counts (from the port's counter) and the group's heat map, the group's longest bar marked; `floorRoughness` changes them; a lane click makes that lane's pixel P |
| Validity terms | `hitShow` 0..2; `backSweep`, `backRule`, `ssrDepthTolerance` | the validity readout (on screen/sky, back face, confidence squared, margins, fades, validity); the back-face strip and the rule toggle |
| Fade curve | `ssrFadeIn`, `ssrFadeOut`; click the chart (`pickFadeLength` -> `fadeProbe`) | the curve over screen-space ray length, its peak (computed), the picked ray's length marked on it, and a clicked length's fade read out |
| Reprojection | `lastYaw` 0..15; `object.teapot.x`; `hitShow` 0..2 | last frame's camera turned back, P's hit reprojected into it, its point read in the last-frame inset with the sample marked |
| Reflection colour | `floorRoughness`; mip inset (`ssrFilter.ssrColor`, `image.level`) | the filtered level; the mip chain; the cone and its circle for P |
| Blur level | `floorRoughness`; `hizLevel`? no; `brightTexel`, `hitChart` | the cone/circle chart and the blur-level readout for P; the compression chart (`hitChart` 2) |
| Resolve | `floorRoughness`; final inset (`ssrResolve.final`) | the resolved image and the weight formula; the four taps and their weights are not a built view (n11) |
| Composition | `ssrComposeStep` 0..3; `skyReflection`, `floorMetallic`, `cameraPitch` | the indirect specular after each stage (none, sky after occlusion, SSR alone, SSR blended) and the env BRDF; the performance panel (`panelPerformance`) |

A pick round-trips: clicking the 3D point that a picked pixel's outline stands for picks that same pixel (a
selftest check).

## 5. A demonstration for every taught topic

| Topic | Worked example (step values) | Explore | Sweep that shows the relation |
|---|---|---|---|
| `gpu-frame` | the frame graph with the SSR section and the history arc (`graph=frame`); the DAG panel with pass cards and arrows (`panelDag`); the pass highlights | click a DAG card: its reads and writes (inspect) | `highlightPasses` follows the narration; the DAG's order is the pass order |
| `rt-gbuffer` | P's normal packed in three bytes (`encodeStep` 0..4, `alphaDynamic` 0..1); the best-fit chart (`fitAngle`, `fitLen`); the normal-roughness inset | click the fit chart: a stored length and its error; `fitAngle` 0..90 sweeps the direction | `fitAngle` 20..80: the angular error chart; `alphaDynamic`: the alpha byte's upper half |
| `rt-fullscreen` | P's 8x8 group (`laneStep` 1) and the thread count; the half-size SSR target | `laneStep` 1..3; `pickX`/`pickY` from the dock | `floorRoughness` across 0.7 drops rough lanes; half size is the fixed path (no `half_size` dock value) |
| `rt-reconstruct` | P: screen, depth, view position (`unproject` 0..1, `mirror` 0..1); the geometric normal from neighbours (`geoStep` 0..5) | `geoStep` 0..5; `pickX`/`pickY` from the dock | `geoStep`: the two extrapolations, the kept side, the tangents and the cross product |
| `rt-depth-raymarch` | the Hi-Z trace stepper (`traceStep` 0..N in fifths; `ssrMaxSteps`, `startStep`, `pushTilt`), the height field, the cross-section | `traceStep`, `hizLevel` 0..9, `fieldLevel`, `ssrMaxSteps` 8..64 | `traceStep`: the walk; `hizLevel`/`fieldLevel`: the pyramid; the cross-section's ray and cell |
| `gpu-divergence` | P's group's iteration heat map (`laneStep` 1..3) | click a lane (`pickLane`): that lane's pixel becomes P | `floorRoughness` 0.15..0.75: the rough/sky lanes drop to zero, the longest bar sets the group's time |
| `rt-reprojection` | the hit reprojected into last frame's camera (`lastYaw` 0..15), the last-frame inset, the "turned N°: N texels from now; read texel" readout | `lastYaw`; `object.teapot.x` (a moving teapot) | `lastYaw`: the hit's point in last frame's image; `object.teapot.x`: the one-frame lag |
| `rt-bilateral` | the weight formula, the final inset, P's blur level; the roughness sweeps (`floorRoughness` 0.3..0.5) | `floorRoughness`; `pickX`/`pickY` from the dock | `floorRoughness`: the blur level and the cone/circle chart; the four taps are not built (n11) |

## 6. Build and check

Each view is built with the base (Phase 4 provides the passes the views read), then checked before the storyboard:
offscreen stills of every view (`home --snapshot --page viewer:<demo>` and `viewer-inspect:<node>.<resource>`),
looked at; the pick round-trip in the selftest; every value above in `render-lab --package godot_ssr
values`. The demonstrations (`demos/*.toml`):

| Demo | Chapter | Shows |
|---|---|---|
| `room` | 1, 7, 8 | the glossy room, SSR on, the frame graph |
| `inputs` | 2 | depth and normal-roughness panes, the picked pixel |
| `pyramid` | 3 | the pyramid levels |
| `trace` | 4 | the stepper, the lanes |
| `hit` | 5 | validity terms, fades, reprojection |
| `blur` | 6 | blur level, filter levels, resolve |
| `compose` | 7 | the composition steps, the performance panel |
