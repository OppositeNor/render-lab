# Interaction review — per chapter, as built (2026-12-24)

**Pass.** A separate self-review pass (subagent slots full; 8/8 story agents). I looked at the chapter as built: the
demonstration of each chapter, its views and stills, and what a viewer can try — `render-lab --package godot_ssr
values` (values the dock can set), `actions` (click handlers), `images`, `clips`, `script check`, and the package's
`script/logic.lam`, `demos/*.toml`, `src/godot/ssr/demos*.rs`, `story/demonstrations.md`. The listener card and the
outline's claims were used only to ask what a curious viewer would reach for. Judged by the lab's interaction kinds:
scene click, inset click, outline/link, selection drawn in the scene, dock value, Play sweep, comparison, free camera.

**Built interactions (verified).**
- **Scene click** (`scene` handler, `script/logic.lam`): in the **trace** demonstration, clicks the half-resolution
  pixel under the pointer into `pickX`/`pickY` (one pixel wide, `pickWidth/Height` 0). Elsewhere it does nothing.
- **Thread-group inset click** (`pickLane`): clicking one of the 64 lanes of P's 8×8 group makes that lane P (its
  pixel, at the group's SSR size); the inset draws the group and its click region (`laneGroup` native).
- **Best-fit chart click** (`pickFitLength`): marks a stored length on the chart; `fitLen` reads out its 8-bit error.
- **Fade chart click** (`pickFadeLength`): marks a ray length on the curve; `fadeProbe` reads out its fade.
- **Dock values**: `ssrEnabled`, `ssrMaxSteps`, `ssrFadeIn`, `ssrFadeOut`, `ssrDepthTolerance`, `floorRoughness`,
  `floorMetallic`, `teapotRoughness`, `skyReflection`, `ssrComposeStep`, `roughnessLimiter`, `pickX`, `pickY`,
  `pickWidth`, `pickHeight`, `traceStep`, `geoStep`, `encodeStep`, `alphaDynamic`, `unproject`, `mirror`, `startStep`,
  `pushTilt`, `hitShow`, `brightTexel`, `fitAngle`, `fitLen`, `fadeProbe`, `backRule`, `backSweep`, `lastYaw`,
  `laneStep`, `hitChart`, `hizLevel`, `fieldShow/Morph/Level/Zoom/Turn/Tilt`, `profileShow`, the room's objects and
  `camera`/`freeCamera`, `frame` size. Each drives the views the storyboard sweeps: a viewer can replay, stop, and
  change every relation the narration shows.
- **Selftest round trips**: the 64 thread lanes (pickLane), the best-fit chart and the fade chart (pickFitLength,
  pickFadeLength), the scene click (`scene` at 41×41 points in the trace demo), and the pick round trip.

## Per chapter

| Chapter | View(s) as built | What the viewer can try | What works | What is missing or weak |
|---|---|---|---|---|
| 1 | `room` (room, glossy floor, SSR), `compose` (composeStep), frame graph (2D), DAG panel | SSR on/off, roughness, metallic, sky reflection, compose step; click a DAG card to inspect; drag the graph | the floor/SSR comparison and the DAG order read at once; the pass cards are clickable (inspect) | the settings beat sweeps values but the readout has no explicit "these are Godot's defaults" hint; the DAG panel's cards are clickable but the picked card's reader is the inspector (chapter 1's map is the graph view, no need to click) |
| 2 | `inputs` (depth/normal-roughness insets, texel readout, P, unproject/mirror, encodeStep, fitAngle chart, geonormal charts), `pyramid` (lanes), `hit`? no | SSR/surface values; `encodeStep` 0–4; `alphaDynamic`; `fitAngle` + click the fit chart; `geoStep` 0–5; `pickX/pickY` via dock; camera/free camera | the packing steps, the best-fit chart (click a stored length), the extrapolation charts and the tangent/cross-product build are all reachable; the readout follows the pick | **the inputs demonstration's hint says "Click the scene to pick a pixel", but the `scene` click only picks in the trace demonstration** (n22); clicking a texel in the depth or normal-roughness inset does not pick it; `pickX/pickY` sliders are the fallback |
| 3 | `trace` (ray, Hi-Z inset, stepper readout), `pyramid` + height field (field, level, cell) | `traceStep` (replay the whole walk), `ssrMaxSteps`, `hizLevel` 0–9, the height-field values (`fieldShow/Morph/Level/Turn/Tilt`), `pickX/Y` (trace only), `laneStep` | the trace stepper and the field levels make the pyramid and the skip visible; `hizLevel`/`fieldLevel` and `traceStep` replay the mechanism | the Hi-Z inset is a picture that cannot be clicked to pick a texel; the height field has no click; `pickX` range in c3-max is a no-op (n17) |
| 4 | `trace` (stepper, Hi-Z inset, cross-section profile, lanes, iteration heat map) | `traceStep` 0–64 (and the fractional fifths), `startStep`, `pushTilt`, `ssrMaxSteps`, `floorRoughness`, `laneStep` 0–3, click the lane group, `pickX/Y` (trace) | the walk is explorable step by step; clicking a lane picks its pixel and the group follows; the push chart and the bounce are shown | the cross-section's P is not clickable; the lane group click is the only way to change P in c4; the `c4-screen` `t_max` has no marker (n18) |
| 5 | `hit` (validity terms readout, ssrColor inset, hitShow, backSweep, backRule, lastYaw, hitChart 0–2, brightTexel, fadeProbe, fade chart) | `hitShow` 0–2, `backSweep` 0–8, `backRule` 0/1 (the cause/effect toggle), `lastYaw` 0–15, `hitChart`, `brightTexel`, `ssrFadeIn/Out`, `ssrDepthTolerance`, `pickX/Y` (dock), click the fade chart, `object.teapot.x` | the back-face rule can be switched off (backRule) and the readout's validity/strip follow; the confidence and fade sweeps change the chart and P's value; the last-frame inset and reprojection can be walked with lastYaw; the fade chart click reads a fade | clicking the ssrColor or lastFrame inset does not pick; the validity terms are a single readout, not switchable one at a time (a viewer cannot turn "not a back face" off directly except via backRule) |
| 6 | `blur` (cone/circle chart, ssrColor mips, mip-level inset, final inset, blur-level readout, weight formula) | `floorRoughness` (cone, circle, mip level), `hizLevel`? no, `pickX/Y` (dock), `ssrFadeIn` etc.; camera; the mip-level and final insets are pictures | the cone/circle chart and the mip insets show the roughness → radius → level chain; the final inset shows the resolve output; the readout's blur level follows the pick | **no resolve-tap view**: the four half-size taps and their depth/normal/roughness weights cannot be explored; `demonstrations.md` promised `resolveStep`/`resolveDepthFactor` (n11); the mip/final insets cannot be clicked |
| 7 | `compose` (composeStep 0–3, sky reflection, specular occlusion, env BRDF, f0, metallic), `room` + performance panel | `ssrComposeStep` 0–3, `skyReflection` 0/1, `floorRoughness`, `floorMetallic`, `ssrMaxSteps` (64–256), `ssrEnabled`, camera pitch; performance panel readout | the compose steps reconstruct the opaque pass's order; the roughness fade and the BRDF scale are sweepable; the performance panel shows per-pass times and the trace/resolve cost; the graph panel highlights the passes | the performance panel is a readout (no per-pass toggling); `f0` can only be changed through `floorMetallic` (no `specular` value), which is enough for the 0.04-default contrast |
| 8 | `room` (SSR off/on, moved sphere, sky absent), frame graph (2D) | SSR on/off, sphere x, floor roughness, composeStep; the map's sections | the takeaways are switchable (SSR off, sphere moved); the graph walk highlights each stage | the "off screen is lost" limit has no object leaving the frame; the sky's reflection is off in the takeaway demo (n12) |

## Answers to the review's questions

- **Picking.** P is outlined in the room and in every screen view; clicking the room in the trace demo picks P, and
  clicking a lane in P's group picks that lane's pixel (round trip tested). The other demos' readouts follow
  `pickX/pickY` set in the dock, but clicking the room there does nothing and no inset picks a texel. (n22)
- **Linking.** Inset outlines link to the 3D point (the trace inset, the region markers); the picked pixel's cell is
  outlined on the pyramid; the lane group's first pixel is the group's origin. The link lines are drawn for the trace
  marker; not every inset has a link.
- **Tweaking.** Every quantity the narration names has a dock value: steps, tolerance, fades, roughness, metallic, sky,
  compose step, encode/geo/trace/start/push/back/last-yaw/lane/fit/fade/hit/field values. What a viewer might reach for
  that the dock lacks: the project setting `half_size` (not exposed as a value; the story does not sweep it), the
  resolve's depth factor, and the filter's weights (constants).
- **Cause and effect.** `backRule` switches the back-face test off and the readout/strip follow; `ssrEnabled` switches
  SSR off; `skyReflection` switches the base reflection; `ssrComposeStep` builds the opaque pass stage by stage;
  `floorRoughness` crosses the 0.6–0.7 band; `lastYaw` turns last frame's camera. `ssrDepthTolerance` changes the
  level-0 tolerance in the trace and confidence. Good coverage of the "because" sentences except the resolve weights
  (n11) and the t_max/off-screen limits (n18, n12).
- **Live data.** The trace/stepper, the last-frame inset, the lane group and the readability of the readouts update
  from the frame's own fetches; the history inset is fetched before the frame settles (fixed in the Nov 10 pass).
- **Reach.** The scene click and the three chart/inset clicks are wired; the hints name the trace click and the inputs
  click (the latter is not wired, n22). The fit/fade charts show their clicked mark and value (`demos-fit_chosen`,
  `demos-fade_probe`); the fit chart title does not say "click" (the fade chart's help does), so a viewer discovers
  the chart interaction by trying or from the control's help text.
- **Restraint.** The proposals not built (resolve taps, inset picking, half_size slider) would add understanding; none
  of the existing controls is filler (every one is used by a storyboard sweep). The story's animations count is met by
  the sweeps and the stepper.

## Findings (also in the ledger)

- **i1 / n22 (P1, fixed hint + kept gap):** the inputs demonstration's hint promised a scene click while the `scene`
  handler picks only in the trace demo. Fixed the hint wording in both languages; the missing click is recorded with a
  recommendation to extend `script/logic.lam` (and its selftest check) to the inputs and other readout demos.
- **i2 / n11 (P1, kept):** the resolve's four taps and weights have no demonstration; `demonstrations.md` described
  `resolveStep`/`resolveDepthFactor` that do not exist. Update `demonstrations.md` to match; the interaction is
  recommended for a later pass.
- **i3 / n23 (P2, kept):** insets are not clickable (depth/normal-roughness, Hi-Z, mips, final, ssrColor, lastFrame);
  a viewer picks by the dock's `pickX/pickY` outside the trace demo. Recommended handlers for the insets.
- **i4 / n17 (P2, fixed in part):** the c3-max and c4-screen `pickX`-only ranges never fired (picked() needs both
  coordinates); the dead ranges are removed from the storyboard.
