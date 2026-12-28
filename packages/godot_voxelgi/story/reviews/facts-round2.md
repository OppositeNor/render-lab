# Fact check, current storyboard (round 2)

Date: 2026-12-24. Scope: does the 2026-11-23 fact check (`facts-ch1-3.md`, `facts-ch4-6.md`,
`facts-ch7-9.md`) still cover the current claims? The 2026-11-23 pass was made on the pre-revision
narration; the revision changed many sentences (see the diff of `a769edf^` to the current
`storyboard.lam`), so every claim the revision **changed or added**, and the items the 2026-11-23
check left as "investigate" or "not measured", were re-checked here. Checkout:
`git -C <godot> rev-parse HEAD` = `ed1daf0bf001b61586d9930840f2f1394092c079` (matches
`source-index.json`). Sources verified by reading the checkout lines (paths relative to `godot/`);
lab claims against the lab code and the selftest report; panel timings against the rendered stills
(`build/reviews/cold-viewer/`).

## What the 2026-11-23 check covered, and what was re-checked

Re-checked (current wording against the checkout):

- **ch1, gate**: Compatibility's VoxelGI functions empty (`drivers/gles3/rasterizer_scene_gles3.cpp:1255-1270`);
  Mobile never pairs an object to a VoxelGI (`servers/rendering/renderer_rd/forward_mobile/render_forward_mobile.h:583`);
  no project setting turns it on/off, and its work runs in a frame whose cull finds one
  (`.../forward_clustered/render_forward_clustered.cpp:1871-1873`); node defaults size 20, subdiv 128
  (`scene/3d/voxel_gi.h:120-121`); quality setting Low 4 / High 6 (`servers/rendering/rendering_server.cpp:3709`);
  default 20 m box -> 15.6 cm cells (lab, `selftest.rs:77-78`). All current.
- **ch1, box / sources**: CPU bake, GPU light and read, CPU copy (README; selftest GPU vs CPU); the
  build's check is the checkout's commit (`tools/video/verify.py:132-134`), as the current sentence says.
- **ch2**: `_find_meshes` visible, bounds touch, GI mode Static (`scene/3d/voxel_gi.cpp:300-360`);
  only triangle surfaces (`scene/3d/voxelizer.cpp:405-408, 487`); a crossing triangle is kept whole
  (tested against the original bounds, `voxelizer.cpp:520-526`); no cells outside the grid
  (`voxelizer.cpp:263-265`); halving rule (`voxelizer.cpp:676-695`); the box stretched to a cube,
  5 cm cells, the top half empty; SAT 9 edge axes, 3 box axes, the triangle's normal, first separating
  axis (`core/math/geometry_3d.h:733-815`); leaf 4 x 4 columns, 1/16 per sample, alpha = hits/16
  (`voxelizer.cpp:110-235`, `voxelizer.h:105`); two 128 x 128 tables, linear albedo, emission x energy
  x camera exposure (`voxelizer.cpp:336-390`; exposure from `camera_attributes`, default 1,
  `voxel_gi.cpp:529-537`).
- **ch3**: fixup divide by alpha, normal zeroed under 0.01, alpha 1 (`voxelizer.cpp:618-634`); direct
  lighting treats a zero normal as facing every way (`voxel_gi.glsl:440-448`), the bounce skips it
  (`voxel_gi.glsl:470`); parent zero colour, alpha = sum/8 (`voxelizer.cpp:662-690`); sort by
  (level, x, y, z), root first, child indices remapped, per-level counts (`voxelizer.cpp:538-570,
  809-821`); 48 bytes: 32 + 16, position 11/10/11, albedo + coverage, RGB9E5, 3 signed normal bytes
  (`voxelizer.cpp:742-805`, `core/math/color.h:135`); three EDT passes (`voxelizer.cpp:868-945`),
  byte = floor(distance) + 1 (`voxelizer.cpp:965-975`); two buffers, R8 3D field, RGBA8 mips, the
  `#if 0` GPU version (`servers/rendering/renderer_rd/environment/gi.cpp:67-140, 2634-2740`). Lab
  sizes 4 / under 3 / 1 MB and 42,289 leaves of 56,376 cells (selftest report; 128 x 64 x 128).
- **ch4**: version bumps only for dynamic range, propagation, two bounces and the bake
  (`gi.cpp:188-189, 251-344`); the light cache's compared fields (`renderer_scene_cull.cpp:3920-3995`);
  32 lights (`gi.h:222`); lights uploaded in cells (`gi.cpp:2971-3010`); direct light
  (`voxel_gi.glsl:284-340, 440-459`); shadow march: field*255-1, jump rounded down to the dominant
  axis's cell step but at least one, occlusion = min, 0.51-cell start offset
  (`voxel_gi.glsl:180-197, 244-263, 298-337`); filtered field readings (`texture(sampler3D...)`);
  area light: edge sum, plain cosine for diffuse (no fit), no 2 pi division
  (`voxel_gi.glsl:345-400`, `servers/rendering/renderer_rd/shaders/area_lights_inc.glsl:343-396`),
  direct lighting's 2 pi division (`area_lights_inc.glsl:322`), no shadow march; write divides by
  the range and stores coverage (`voxel_gi.glsl:544-552`); the anisotropy parameter is declared and
  never read (`voxel_gi.glsl:97`); clip count rises as the range falls (stills: 260 at 2, 869 at 1).
- **ch5**: mips sum children / mix(8, count, propagation) (`voxel_gi.glsl:530-552`); six bounce cones
  0.25 + five at 0.15, tan 0.577, start 1.5, stop at 0.95, max distance = the box diagonal, LOD =
  log2(diameter), albedo x dynamic range (`voxel_gi.glsl:470-527`); 11 steps, 0.64 alpha on the last
  cone (stills and readout); second bounce added to direct, then mips and write again
  (`gi.cpp:3098-3140`).
- **ch6**: GI-mode flags, six orthographic views, 16 texels a cell, 4 oversampled maps + one per mip
  (`gi.cpp:2770-2800, 3179-3260`); material outputs albedo/normal/depth/ORM/emission
  (`scene_forward_clustered.glsl:3000-3014`); lighting with the unclamped `light_count`
  (`gi.cpp:3295`, `voxel_gi.glsl:600-622`); shrink /4 off-mip, /mix(8,count,propagation) on-mip
  (`voxel_gi.glsl:642-655`); plot split by z_frac over two cells and blended (`voxel_gi.glsl:660-710`);
  12 dispatches a view (1 + 4 + 7), 72 an object (`gi.cpp:3328-3390`); the 32-light limit absent in the
  dynamic light loop.
- **ch7**: tag two indices, 0xFF none (`render_forward_clustered.cpp:1038-1060`,
  `scene_forward_clustered.glsl:3034-3040`), 8 instances (`gi.h:449`); pixel xform, outside test,
  edge fade = 1 - max(|2 p / bounds - 1|), blend sum division (`gi.glsl:533-620, 655-665`); Low four
  45-degree cones weight 0.25 and the 45-degree trace (radius = distance, one mip per step, alpha
  stop, box exit, max distance) (`gi.glsl:508-531, 574-590`); High six cones at 30 degrees
  (`gi.glsl:557-573`); reflection squares roughness and uses tan(roughness x 0.99 pi / 2)
  (`gi.glsl:598-606, 633`), 72.2 degrees at roughness 0.9 (fact check) and about 0.4 degrees at 0.06;
  range and exposure restored, energy folded into the range (`gi.cpp:3892`), alpha, interior forcing
  alpha 1 (`gi.cpp:3896`, `gi.glsl:601-604`), two RGBA16F buffers (`gi.cpp:3985-4000`);
  `if (normal.length() > 0.5)` (`gi.glsl:620`). For the `.length()` quirk, a GLSL test composed with
  `glslangValidator` and read back with `spirv-dis`: `vec3(1,0,0).length()` compiles to the constant
  `3`, so the test is always true.
- **ch8**: panel pass names and rows (stills: `voxelgiComposeCS`, `scene pass`, `voxelgiGiCS`,
  `depth pre-pass`, `overlay`, `composite`); the plan's gate (`gi.cpp:3067`, `update-gate`), the
  cache's fields, relight on change; bounce longest of the light rows (stills: 40-50 ms against
  mip 8-10, write 5-9, light 2; the direct light pass is 2 ms); 64 cells a workgroup
  (`voxel_gi.glsl:10`); 1 + 7 + 8 = 16 dispatches, 32 with two bounces (`gi.cpp:3098-3140`;
  selftest: 32 / 16); out-of-range, back-face and below-0.01 attenuation skipped before the march
  (`voxel_gi.glsl:290-295`); jump one cell short, at least one cell along the dominant axis
  (`voxel_gi.glsl:192, 244-263`); Low 7 steps, 4 x 7 = 28 (selftest); High six narrower cones; the
  docs claim better reflections (`doc/classes/ProjectSettings.xml:3079`) while the code changes only
  the diffuse cones (`gi.glsl:557-590`); rough 2 / mirror 381 steps (selftest), half-cell minimum,
  no skipped cells; half resolution: half-size buffers (`gi.cpp:3985-4000`), the top-left pixel of
  each 2 x 2 (`gi.glsl:708-714`), quarter dispatch (`gi.cpp:4267-4271`), MSAA nearest-normal vs
  plain bilinear (`scene_forward_clustered.glsl:1983-2016`), no depth weight, two-pixel steps, docs
  on polygon edges and resolution (`ProjectSettings.xml:3062`).
- **ch9**: buffer mix by alpha (`scene_forward_clustered.glsl:2019-2022`); AO and albedo after, then
  SSR and environment reflectance; transparent surfaces in the alpha list, tracing four forward
  cones (`render_forward_clustered.cpp:1028-1060`, `scene_forward_gi_inc.glsl:74-97`); fog reads
  every mip inside the box (`volumetric_fog_process.glsl:706-725`); the debug view's missing
  multiplication by the range (`voxel_gi_debug.glsl:94-96`); area lights cast no shadows in the
  light passes; server default bias 1.4 vs VoxelGIData 1.5 (`gi.h:87`; the lab uses 1.5).

## Corrections in this pass

1. **c8-panel (P0, wrong)**: "It takes most of the frame." The measurement depends on the device: on
   llvmpipe the current panel shows `voxelgiComposeCS` at 708-723 ms and `scene pass` at 552-613 ms
   (stills at 6.8 s and 38.7 s), the scene second at about 30-34%; on the RTX 4050 it shows `scene
   pass` 5.33 ms against `voxelgiComposeCS` 4.45 ms (still 63538), the scene the largest row but
   49.6% of 10.75 ms, under half. "Most" is false on llvmpipe and machine-dependent (and not over
   half) on the RTX. The 2026-11-23 check had marked this "investigate, not measured here". Removed
   the sentence in both editions; the surrounding sentences identify the row and the screen pass
   without the claim.
2. **c2-material (P1, undefined term / no reason)**: "camera settings" -> "camera attributes" with
   the effect ("so it matches that camera's exposure, or one when none are set"), matching
   `_get_camera_exposure_normalization` (`voxel_gi.cpp:529-537`). Both editions.
3. **c1 source coverage**: the three callouts on 2D graph beats (`bake-entry`, `relight-gate`,
   `process-gi`) are not drawn (lab), and `bake-entry`/`relight-gate`/`process-gi` were not in
   chapter 1's `sources`; `sdf-edt`, `dynamic-views` and `gi-buffer-mix` cover the other graph
   beats' claims. Added to chapter 1's `sources` and the `c1-sources` beat (both editions; cue lists
   are English). The `c1-sources` card now leads with them; it fits 5 of the 13 entries (the 6th,
   `process-gi`, is in the chapter's list and the reading guide but not on the card: lab, kept).

## Simplified, and kept with a reason

- **c3-field**: the byte encoding's cap at 254 is not narrated ("rounded down, and adds one"); the
  inspect text has it ("at most 254, plus one", `source-index.json` sdf-encode). The lab's 128-cell
  box never reaches the cap (largest distance under 182); the narration's "only a leaf ever stores
  zero" is true regardless.
- **c7-tag**: "Each object keeps the first two VoxelGIs it overlaps" is the stable-overlap case;
  Godot keeps the culler's set order, which an ending overlap can reorder (2026-11-23 check,
  simplified). A third VoxelGI never lights the object. The inspect text says "in the order the
  culler's set gives them".
- **c7-low**: "the cone's radius always equals the distance it has travelled": in the 45-degree trace
  the radius is `max(0.5, dist)` and the trace starts at the bias, 1.5 cells, so the clamp never
  binds and each step doubles the distance (the readout at the first step shows 1.5). The 2026-11-23
  check called the general formula "equal from half a cell on"; on this trace "always" holds.
- **c8-cones**: "at most seven steps" is at the lab's default bias 1.5 (selftest; the bias is a
  `[gi]` value in the dock). The 2026-11-23 check suggested saying "at bias one and a half"; the
  beat says "In this box", and the box is shown at that default.
- **c8-half**: the lab's cost split shows the left pane at full resolution and the right pane as the
  live setting; the cue turns the setting on at the word "on", so the right title reads "full
  resolution" until then (see cold-viewer V19).
- **c6-modes**: the lab draws each point 4x brighter than its texel's light (`demos/dynamic_object.rs`:
  "drawn four times brighter than stored"), a display choice; said on screen and in the readout.
- **c1-parts**: "a blend of the eight smaller cells" is `mix(8, count, propagation)`, not a plain
  average (2026-11-23 check); c3-parents states the divisor, so "blend" is the right word.
- **c4-write**: "the light passes still receive an anisotropy value" — the parameter is in `Params`
  and unread (`voxel_gi.glsl:97`); the sentence's gloss ("a strength for light that changes with
  direction") is the term's general meaning, not a claim about the unused value.
- **c8-panel**: the bar is `mean / sum of pass means`, which the panel calls "its share of the
  frame's GPU time" (`lab/src/ui/graph_panel.rs:300-310`); the narration follows the panel's word.
- **Performance-panel and source-card cuts**: shared lab; see the ledger (`kept: out-of-scope (lab)`).

No incorrect claim remains in the current storyboard; the 2026-11-23 check's corrections (the area
light's net factor, diffuse LTC's plain cosine, only the mips past the finest dividing like the mip
pass, sort before fixup, verify.py's commit check, the stray brace, the dynamic teapot on the GPU)
are all in the current text.
