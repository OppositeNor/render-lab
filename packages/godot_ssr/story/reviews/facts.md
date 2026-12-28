# Fact check — Godot SSR story

Engine: Godot Engine 4.7.2-stable, commit `ed1daf0bf001b61586d9930840f2f1394092c079` (verified with `git -C <checkout> rev-parse HEAD`).
Method (2026-12-24): every factual sentence of `video/storyboard.lam` was checked against the checkout, claim by claim, with
the source index and research as navigation and the actual source lines as evidence. XERJ (prefix `godot`) was used for
discovery only; each line below was read in the checkout at the recorded commit. Lab claims (shader port, counts, the
performance panel, the fade peak) were checked against the package's `src/` and the prepared timeline / stills.
Verdicts: **verified**; **correct but simplified** (the simplification is stated in the narration, or is the standard
gloss of a general term); **fixed** (a narration change was needed and applied); **kept** (not a source claim).

## Chapter 1 — Where SSR runs

| Claim (beat) | Verdict | Evidence |
|---|---|---|
| SSR is off by default; Environment holds the settings; max steps 64, fade-in 0.15, fade-out 2.0, depth tolerance 0.5 (c1-settings) | verified | `scene/resources/environment.h:123-128` (ssr_enabled = false, ssr_max_steps = 64, ssr_fade_in = 0.15, ssr_fade_out = 2.0, ssr_depth_tolerance = 0.5) |
| The half-size switch is a project setting, on by default; SSR traces a quarter of the pixels (c1-settings) | verified | `servers/rendering/rendering_server.cpp:3781` (`rendering/environment/screen_space_reflection/half_size`, true); `servers/rendering/renderer_rd/effects/ss_effects.cpp:1434` (size = internal/2) |
| The five SSR passes: downsample, Hi-Z, trace, filter, resolve, before the opaque pass (c1-map, c1-map-opaque) | verified | `ss_effects.cpp:1504, 1560, 1611, 1658, 1689`; frame order in `render_forward_clustered.cpp:1639-1641` (`_process_ssr` before the opaque pass); `scene_forward_clustered.glsl:2197-2228` (opaque pass's SSR block) |
| The colour is copied after the transparent pass (c1-history-copy) | verified | `render_forward_clustered.cpp:2449-2453` (Copy Framebuffer for SSIL/SSR after the transparent pass) |
| The next frame's trace reads the copy (c1-history-read) | verified | `screen_space_reflection.glsl:9, 287` (`source_last_frame`, `textureLod(source_last_frame, reprojected_pos.xy, 0)`) |
| Runs only in Forward+; skipped for reflection probes and transparent backgrounds (c1-settings) | verified | `render_forward_clustered.cpp:1879-1884` (transparent_bg warns and disables); `render_forward_clustered.cpp:1614` (SSR needs the Forward+ render-buffer data, absent for reflection probes); `render_forward_mobile.cpp:870` ("not using ssr/sss (currently not supported)") |
| The floor is black with SSR off and the sky's reflection off (c1-adds) | fixed | The lab sets `skyReflection 0` (baseRoom), i.e. `Environment.reflected_light_source = Disabled`; Godot's default would reflect the sky. The narration now says "with the sky's reflection off it is black" (was "with nothing to reflect"). Evidence: `render_scene_data_rd.cpp:198-202` (reflection source sky/background); `c1-problem` turns it on (skyReflection 0→1). |
| SSR skips surfaces of roughness ≥ 0.7 (c1-adds) | verified | `screen_space_reflection.glsl:125-128` (roughness ≥ 0.7 writes zero colour and level) |
| "Without SSR, the floor can only reflect the sky" (c1-problem) | verified | `render_scene_data_rd.cpp:198-202` (reflection source sky/background; Disabled leaves none); the lab's room has no reflection probe. |

## Chapter 2 — Depth, normals, and one thread per pixel

| Claim | Verdict | Evidence |
|---|---|---|
| With SSR on, the depth pre-pass writes a normal-roughness target (c2-prepass) | verified | `render_forward_clustered.cpp:1925-1936` (PASS_MODE_DEPTH_NORMAL_ROUGHNESS when using_ssr) |
| rgb = normal × 0.5 + 0.5, per component byte, minus one dark, one bright; view space (c2-prepass) | verified | `scene_forward_clustered.glsl:3020` (`encode24(normal) * 0.5 + 0.5`); `screen_space_reflection.glsl:115-116` (decode, normalize) |
| The normal is scaled to touch the cube [-1, 1]^3, then shortened to the best length; lookup table by direction; 126 lengths on a 1024×1024 grid at start-up (c2-pack) | verified | `scene_forward_clustered.glsl:1185-1202` (`result = v / maxNAbs; result *= fFittingScale`); `best_fit_normal.glsl:20-35` (loop nstep 1.5..126.5 = 126 lengths), `:37-42` (1024×1024 dispatch, folded-cube `dir`), fetched at `encode24` :1196 |
| Roughness is scaled by 127/255, filling the lower half; dynamic objects store 1 − that, in the upper half; a value > 0.5 marks a dynamic object (c2-pack) | verified | `scene_forward_clustered.glsl:3022-3028` (`w *= 127/255`; `INSTANCE_FLAGS_DYNAMIC` → `1 - w`); `screen_space_reflection.glsl:118-121` (decode: > 0.5 → 1 − w, then / (127/255)). "Moving object" glosses `INSTANCE_DATA_FLAGS_DYNAMIC` (`render_forward_clustered.cpp:1071-1075`: transform changed, skinned mesh, particles, multi-mesh with motion). |
| Every SSR pass is a compute pass, one thread per pixel, 8×8 groups; half size; the downsample keeps the nearest depth of each 2×2 and its normal-roughness (c2-threads) | verified | `screen_space_reflection.glsl:7` and down/hiz/filter/resolve `layout(local_size_x = 8, local_size_y = 8)`; `screen_space_reflection_downsample.glsl:23-27, 36-58` (max depth wins, winner's texel copied); `ss_effects.cpp:1434, 1504-1542` |
| Depth is reversed (near = 1, far = 0), so the nearest surface has the largest value (c2-threads) | verified | `screen_space_reflection_downsample.glsl:23` comment "with reversed Z that is the nearest surface"; `render_scene_data_rd.cpp:44` `set_depth_correction(flip_y)` defaults `p_reverse_z = true` (`core/math/projection.h:76`) |
| The inverse projection gives P's view-space point from screen position and depth (c2-position) | verified | `screen_space_reflection.glsl:50-57` (`compute_view_pos`: NDC → inv_projection → /w) |
| The true normal is rebuilt from two depths on each side per axis; the side whose extrapolation is closer to the centre is kept; kept side gives a tangent; cross product is the normal (c2-geonormal) | verified | `screen_space_reflection.glsl:67-93` (H/V ±1, ±2; `he/ve = abs((2*H.xz − H.yw) − depth_c)`; `h_sign = he.x < he.y ? −1 : 1`; `h_der`, `v_der`; `cross(v_der, h_der)`); the reason (a normal map can tilt the stored normal away from the surface) is the code's use of the geometric normal for the bias and bounce: `screen_space_reflection.glsl:131-143`, and the pre-pass's normal is the shading normal (`scene_forward_clustered.glsl:1442` in research). |

## Chapter 3 — The depth pyramid

| Claim | Verdict | Evidence |
|---|---|---|
| Ten levels at half size; each keeps the max (nearest) of its 2×2 parents; odd sizes read a third row/column; one dispatch per level; stop at a side of one (c3-why, c3-max, c3-levels) | verified | `ss_effects.cpp:1436-1448` (mip count: both sides halved while both > 1); `:1560-1606` (one dispatch per level, odd variants); `screen_space_reflection_hiz.glsl:25-44` (max of 4, odd width/height add rows/cols) |
| A cell is skipped when the ray leaves before reaching the cell's depth (c3-skip) | verified | `screen_space_reflection.glsl:184-220`: `depth_t = (cell_depth − start.z) * dz` (`:190`), `edge_t` (`:192-195`), `hit = facing_camera ? t <= depth_t : depth_t <= edge_t` (`:197`); a miss sets `t = edge_t` and climbs (`:214-218`); the start is advanced out of its own cell (`:172-182`) |
| "Suppose P … tested every pixel … hundreds of steps" (c3-why) | correct but simplified; see note | The naive pixel walk is not measured in the code; research derives up to ~1100 half-pixels across a full diagonal (`story/research.md` line 1069). The accepted visual in c3-why is the Hi-Z trace, not a linear walk (see notes n8). |
| "On a higher level, the same test lets one step skip a cell many texels wide" (c3-skip) | verified | `screen_space_reflection_hiz.glsl` (a level-`l` cell covers 2^l SSR texels); `compute_cell_count` (:38-42) |

## Chapter 4 — Marching the ray

| Claim | Verdict | Evidence |
|---|---|---|
| Sky pixels (depth 0) and roughness ≥ 0.7 are not traced (c4-start) | verified | `screen_space_reflection.glsl:111` (`screen_pos.z != 0.0`), `:125-129` |
| The start is pushed off the surface along the true normal by `1 − cos⁸` of the angle between stored and true normals; up to one view-space unit at 90° (c4-start) | verified | `screen_space_reflection.glsl:133-134` (`pos += geom_normal * (1 - pow(clamp(dot(normal, geom_normal), 0, 1), 8))`); comment `:133` "to prevent self intersections" |
| The view direction is reflected about the stored normal; a ray pointing into the true surface is reflected again about the true normal (c4-start) | verified | `screen_space_reflection.glsl:137-143` (`ray_dir = normalize(reflect(view_dir, normal))`; `if (dot(ray_dir, geom_normal) < 0) ray_dir = normalize(reflect(ray_dir, geom_normal))`) |
| Source order: push first, then view_dir/reflect (c4-start) | fixed | `screen_space_reflection.glsl:134` pushes `pos`; `:137-138` computes `view_dir = normalize(pos + eye_offset)` and `ray_dir = reflect(...)` from the pushed point. The narration's "Then it pushes" reversed the order; now "It also pushes the start…" (n5). |
| The ray's end is one view-space unit along the ray; the point behind the camera is pulled back to the camera plane (z = −0.00001) (c4-screen) | verified | `screen_space_reflection.glsl:145-150`; research notes the comment says near plane but the code clips to the camera plane |
| The screen-space ray is scaled so depth changes by 1 per unit t; `depth_t = (cell_depth − start.z) * dz` with no division (c4-screen) | verified | `screen_space_reflection.glsl:154-157` (`ray_s /= abs(ray_s.z)`), `:190` |
| `t_max` is the nearest screen-edge exit; the loop stops there (c4-screen, c4-exits) | verified | `screen_space_reflection.glsl:161-165` (`t_max = min(t2.x, t2.y)`), `:184` (`t < t_max`), `:241` (`t >= t_max` → validity 0) |
| First step begins in the next cell on level 0 (c4-screen) | verified | `screen_space_reflection.glsl:172-182` |
| The loop: cell on the current level; edge_t; depth_t; hit test; advance; level ±1; `cur_level >= 0 && cur_iteration > 0 && t < t_max` (c4-climb, c4-hit) | verified | `screen_space_reflection.glsl:184-220` |
| At level 0, a ray more than the tolerance behind the surface is rejected and stays at level 0; a hit at level 0 lowers the level to −1 (c4-hit) | verified | `screen_space_reflection.glsl:200-208` (`z0 − z1 > tolerance` → `hit = false; mip_offset = 0`), `:218` (level + mip_offset), `:184` (level < 0 ends) |
| The loop ends on 64 steps (default), the ray stops where it is, and validity weighs it (c4-exits, c4-hit) | verified | `screen_space_reflection.glsl:169-170, 184, 219` (`cur_iteration` starts at `num_steps` = 64, decrements each iteration); after the loop the validity terms (`:231-284`) run on the reached position |
| The group is 8×8; lanes run in lockstep; the longest lane sets the wave's time; sky/rough lanes finish at once and wait (c4-lanes) | verified | `screen_space_reflection.glsl:7` (8×8 group); `:111-129` (early return for sky and ≥ 0.7); the bars/group are the lab's GPU counts (demos `laneStep`, `laneGroup`); the lockstep/wave statement is the standard GPU execution model for a group, not a Godot-specific claim. |
| Worked walk of pixel (366, 294): 0m 1m 2m 3m 4h 3h 2m 3h 2h 1m 2h 1h 0h (c4-climb/c4-hit narration) | verified | The lab's trace of that pixel at 550×540: `story/story.lam` notes the walk; the cross-section stills show level 0→1→2→3→4 (misses), 4h→3, 3h→2, 2m→3, 3h→2, 2h→1, 1m→2, 2h→1, 1h→0, 0h (−1); matches the narration's sequence. |

## Chapter 5 — Is it a hit, and what colour

| Claim | Verdict | Evidence |
|---|---|---|
| Validity is written into the alpha of the SSR colour; invalid hits still write a blur level (c5-validity) | verified | `screen_space_reflection.glsl:231-233, 287, 327-328` (`color.a = validity`; `imageStore(output_color, pixel_pos, color)`; level written even when colour is 0) |
| A ray that left the screen or ended on sky gets validity 0 (c5-validity) | verified | `screen_space_reflection.glsl:240-243` (`if (t >= t_max || hit_depth == 0.0) validity = 0.0`) |
| A back-facing hit is rejected only within two SSR pixels of the start on both axes (c5-validity) | verified | `screen_space_reflection.glsl:245-250` (`all(lessThan(abs(screen_ray_dir.xy * t), 2.0 / screen_size))`; `dot(ray_dir, hit_normal) >= 0` → 0); the two-pixel limit is a code constant (stated as Godot's choice) |
| Confidence = 1 − smoothstep(0, tolerance, distance), squared into validity (c5-confidence) | verified | `screen_space_reflection.glsl:252-257` (`delta = length(cur_pos - hit_pos)`; `confidence = 1 - smoothstep(0, depth_tolerance, delta)`; `validity *= clamp(confidence*confidence, 0, 1)`) |
| The margin fades near the edges of last frame's image (c5-confidence) | verified | `screen_space_reflection.glsl:259-268, 284` (`margin_blend = smoothstep(0, margin.x*margin.y, margin_grad.x*margin_grad.y)`; `validity *= fade * margin_blend`) |
| Fade in = `ray_len^fade_in`, fade out = `(1 − ray_len)^fade_out`, both over the ray's screen length; peak 0.58 at 0.07 with defaults (c5-fades) | verified | `screen_space_reflection.glsl:270-276`; the peak values are computed by the lab (`fadePeak`, `fadePeakLength` in the package's natives); the maximiser of x^0.15 (1−x)^2 is x ≈ 0.0698, value ≈ 0.580 |
| The colour is last frame's at the reprojected point; the reprojection is camera-only; a moved object lags a frame; a surface that just came into view reads the wrong colour (c5-where) | verified | `screen_space_reflection.glsl:224-229, 287` (reprojection matrix, `textureLod(source_last_frame, reprojected_pos.xy)`); `render_forward_clustered.cpp:1496-1505` (reprojections from camera transforms only, no motion vectors) |
| The copy is taken after the reflections are drawn, so reflections of reflections build up one bounce a frame (c5-where) | verified | `render_forward_clustered.cpp:2449-2453` (copy after opaque and transparent passes); the copy holds the opaque colour after the SSR blend (`scene_forward_clustered.glsl:2197-2228`) |
| The colour is multiplied by validity; then divided by 1 + luminance; the blur; the resolve undoes the division (c5-compress, c6-resolve) | verified | `screen_space_reflection.glsl:287-291` (`color = last_frame * validity; color.rgb /= 1 + dot(color.rgb, rec709)`); `screen_space_reflection_resolve.glsl:38-40` (`color.rgb /= 1 - dot(color.rgb, rec709)` — the exact inverse for a single luminance); `scene_forward_clustered.glsl:2218-2221` (full-size path inverts too) |

## Chapter 6 — Blurring by roughness

| Claim | Verdict | Evidence |
|---|---|---|
| Cone half-angle = roughness × 90°; the circle inscribed where the cone reaches the hit gives the blur radius (c6-cone) | verified | `screen_space_reflection.glsl:294-312` (`cone_angle = min(roughness, 0.999) * pi/2`; `op_len = 2 tan(cone) ray_len`; inscribed-sphere radius formula) |
| Mip level = log2(radius_px / 16 + 1); clamped; lowered for long rays (c6-chain) | verified | `screen_space_reflection.glsl:318` (`clamp(log2(blur_radius * max(w,h)/16 + 1), 0, mipmaps−1)`), `:324` (`mip_level *= pow(clamp(1.25 − ray_len, 0, 1), 0.2)`; factor < 1 for ray_len > 0.25). The 16 is Godot's constant; the narration says "sixteen" without a reason. |
| Mip level stored in R8 as level/14 (c6-miplevel, c6-chain) | verified | `screen_space_reflection.glsl:328` (`imageStore(output_mip_level, ..., vec4(mip_level / 14.0, ...))`); `ss_effects.cpp:1460` (`RB_MIP_LEVEL` R8_UNORM); read ×14 at `resolve.glsl:35` and `scene_forward_clustered.glsl:2209` |
| Filter: each level from the one before; each fetch is a 2×2 bilinear average; 7×7 Gaussian; invalid texels weigh min(0.2 × level, 1) (c6-filter) | verified | `screen_space_reflection_filter.glsl:21-32` (7 weights; `get_weight = mix(clamp(mip_level * 0.2, 0, 1), 1.0, c.a)`), `:34-102` (7 horizontal + 7 vertical taps), `:104-106` (bilinear fetch at the parent corner → 2×2 average), `:130` (store); `ss_effects.cpp:1658-1687` (one dispatch per level) |
| Resolve: 4 half-size taps around each full-size pixel, each at its own blur level; weights = exp(−2048 |Δd|) exp(−32(1 − n·n′)) exp(−16 |Δr|); bilinear weights; uncompress per tap; normalise (c6-resolve) | verified | `screen_space_reflection_resolve.glsl:23-56` (taps, `mip_level = source_mip_level * 14`, invert tone map, depth/normal/roughness exponentials), `:65-96` (bilinear weights, weighted sum, normalise); `ss_effects.cpp:1689-1722` (resolve pass) |
| SSR can run at full size; then the opaque pass picks the level and undoes the compression (c6-resolve) | verified | `render_forward_clustered.cpp:758-772` (`RESOLVE_SSR` flag = no resolve, full size); `scene_forward_clustered.glsl:2199-2221` (reads `ssr_mip_level_buffer`, `ssr_mip_level *= 14`, divides by 1 − luminance) |

## Chapter 7 — Into the final image

| Claim | Verdict | Evidence |
|---|---|---|
| Without SSR the floor's indirect specular comes from the sky's reflection; Godot reads the sky along the reflected direction bent toward the normal by roughness²; specular occlusion dims it from the ambient light's brightness (c7-before) | verified | `render_scene_data_rd.cpp:198-202` (reflection source sky/background); `scene_forward_clustered.glsl:1705-1706` (`ref_vec = reflect(-view, normal); ref_vec = mix(ref_vec, normal, roughness*roughness)`), `:1727` (radiance map), `:2175-2182` (default branch: ambient luminance × 2, clamped ×4, metal boost; `indirect_specular_light *= specular_occlusion`). The scene has no bent normal map, so the `#else` branch at :2175 runs. |
| SSR is laid over the sky's reflection by validity; sky × (1 − a) + SSR (premultiplied); a roughness 0.6→0.7 fade in the opaque pass (c7-blend) | verified | `scene_forward_clustered.glsl:2224` (`ssr *= smoothstep(0, 1, 1 − clamp((roughness − 0.6)/0.1, 0, 1))`), `:2227` (`indirect_specular_light = indirect_specular_light * (1 − ssr.a) + ssr.rgb`) |
| The environment BRDF scales the whole indirect specular after the blend; f0 = 0.04 for a dielectric (specular 0.5), albedo for a metal (c7-brdf) | verified | `scene_forward_clustered.glsl:2253-2260` (`envBRDF = prefiltered_dfg(roughness, NdotV)`; `indirect_specular_light *= energy_compensation * ((f90 − f0) * envBRDF.x + f0 * envBRDF.y)`); `scene_forward_lights_inc.glsl:82-87` (`F0`: `0.16 * specular²` = 0.04 at 0.5; `mix(dielectric, albedo, metallic)`) |
| The trace and resolve are the costliest SSR passes (c7-cost) | verified (lab measurement) | The performance panel in the recording (frame 48555): scene 5.04 ms; ssrResolve 0.11 ms; ssrTrace 0.10 ms; ssrFilter 0.03; ssrDownsample 0.03; ssrCopyLastFrame 0.03; ssrHiz 0.02. This is the lab's measured port on the recording machine (RTX 4050), not a Godot constant; on another device the ordering may differ. |
| Trace at a quarter of the screen's pixels (half size), each ray up to many steps; resolve at every full-size pixel (4 taps); sky/rough skip the trace; filter and resolve visit every pixel (c7-cost) | verified | `ss_effects.cpp:1434` (half size); `screen_space_reflection.glsl:125-129` (early out); `screen_space_reflection_resolve.glsl:58-63` (one invocation per full-size pixel); `ss_effects.cpp:1658-1689` (filter per SSR pixel per level; resolve per full pixel) |

## Chapter 8 — The frame again

| Claim | Verdict | Evidence |
|---|---|---|
| One ray per half-size pixel, through a pyramid of depths; reuses last frame's colour; blurs by roughness with mip levels (c8-takeaways) | verified | as chapters 4-6 above |
| SSR knows only depths, normals, and last frame's colour; can reflect only what was on screen; off-screen is lost; moved lags; fades cap validity at 0.58 (c8-takeaways) | verified / simplified | Inputs: `source_hiz` (depth), `source_normal_roughness` (normal + roughness), `source_last_frame` (last frame), projections (`screen_space_reflection.glsl:9-21`). The list "depths, normals, and last frame's colour" omits roughness and the camera matrices; the point (no scene geometry) is right. The fade cap is `fade · margin · confidence²` ≤ fade ≤ 0.58 (`:274-284`). |
| P's path through the frame: pre-pass, march, last frame's colour, blur, validity (c8-walk-*) | verified | `render_forward_clustered.cpp:1483-1508` and `ss_effects.cpp:1467-1722` (pass order); `scene_forward_clustered.glsl:2197-2228` (opaque blend) |

## Note on claims about the lab

- "The lab's study room" / "the demo" statements are lab claims; the values come from the package's `demos/*.toml` and `story.lam`, and the lab's own numbers (`fadePeak`, the pick pixel, the trace steps) from its code and prepared timeline.
- `c1-adds` "with the sky's reflection off": the lab's `baseRoom` sets `skyReflection 0` (`Environment.reflected_light_source = Disabled`); `c1-problem` and chapters 7-8 turn it on where the sky's reflection is shown. The narration now says the sky's reflection is off in the opening.
- `c4-start` order: the shader pushes the start at `screen_space_reflection.glsl:134`, then computes `view_dir` and the reflection at `:137-138`; the narration's "Then it pushes" was fixed to "It also pushes".
- `c8-takeaways` last line: the "sky's reflection" is named while the demo's `baseRoom` has the sky's reflection off; the fades' 0.58 cap is verified; the visual is recorded as a finding (n12), not a fact error.
