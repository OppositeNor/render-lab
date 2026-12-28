# Cold-viewer review — stills only (round 1, 2026-12-24)

**Pass.** A separate self-review pass (subagent slots were full; 8/8 story agents). I looked at the stills in order
without the narration: the prepared beat-midpoint stills in `build/video/en/snapshots/` (63, one per beat) plus
additional stills rendered with a short run for the beats whose views need the read-back settled
(`build/review/warm/`: c3-why 15250/15600, c3-max 17320, c3-skip 19307, c4-exits 29080, c8-takeaways 51400, and the
before/after captures of the c3-skip and c6/c7 source cards from the earlier previews). Each still was seen with its
beat id and time only. No narration, source, outline or storyboard markup. Listener card as in the cold-listener
review.

**How to read the flags.** (1) I cannot tell what the main subject is, or two things compete; (2) an object or mark is
there but I cannot say what it is; (3) the subject does not stand out from its background, is cut off, hidden, or too
small; (4) a label, number, or formula cannot be read at the size shown; (5) between two stills of the same beat I
cannot tell what changed.

## What each chapter shows

- **c1:** 0:15 the room with a black glossy floor, two boxes, sphere, teapot; 0:49 the same room with the sky reflected
  in the floor; 1:14/1:27 a dark frame-graph screen with pass boxes and wires (SSR section lit, then opaque); 1:47 the
  room with a frame-graph panel of pass cards (Trace and Filter cards with small pictures, arrows between them);
  2:15 the room with the settings readout (Environment values) and sliders. Readable and one subject each.
- **c2:** 4:29 the room with P on the floor, a normal-roughness inset (pastel colours), a readout of P's bytes
  (screen pos, depth, view pos, world pos, normal, roughness); 5:34 the room with the best-fit normal chart (error over
  stored length), a shortened-normal arrow and the cube; 6:32 the room with P's 8×8 group, thread markers, and a
  readout; 7:03 the room with P and the free camera; 7:39 the room with two depth charts (along x, along y) and P under
  the teapot's edge. Each still has one chart or inset and one subject.
- **c3:** 8:35 the room with a trace inset (Hi-Z level 0) and a readout of P's iteration; 9:02 a grey height field of
  the room with P; 9:42 the height field, a code panel; 9:57 the height field at a higher level; 10:44 the cross-section
  chart with P and columns (the ray not yet drawn at this point); 11:18 the height field tilted back; 11:33 the source
  card.
- **c4:** 12:04 the room with the Hi-Z level 0 inset, P's ray, the push chart, the true-normal arrow; 13:05 the height
  field with P and its ray, code panel; 14:08 the cross-section with P, the ray, one lit cell, labels "leaves the
  cell" / "reaches the cell's depth (off the chart)"; 15:16 the cross-section at the end, P, ray, code; 16:25 the
  profile with P and the ray; 16:32 the room with the 8×8 iteration heat map and the readout; 16:54 the room with a
  camera path; 17:14 the source card.
- **c5:** 17:47 the room with the ssrColor inset (a small reflection image), the fade chart and the validity readout;
  18:34 the room with the confidence chart and P's hit; 19:14 the room with the fade chart (peak and P's mark); 20:01
  the room with the last-frame inset, the reprojected hit line and labels "last frame's camera" / "the hit"; 20:41 the
  room with the compression chart; 20:52 the room with no panel; 21:05 the source card.
- **c6:** 21:22 the room with the cone/circle inset and the code panel; 21:58 the room with the cone inset and the
  ssrColor mip inset; 22:24 the room with the mip-level inset; 22:57 the room with the mips inset at level 2; 23:49 the
  room with the cone inset, the weight formula, the final inset and the readout; 24:22 the room; 24:40 the source card.
- **c7:** 24:47 the room with the sky reflection in the floor, the compose code panel; 25:34 the room with SSR blended
  into the floor; 26:09 the room; 26:53 the performance panel with pass rows and a GPU-time plot; 27:23 the room;
  27:42 the source card.
- **c8:** 27:50–28:28 six short frame-graph stills with different sections lit; 28:43 the room with the reflections;
  28:43–29:20 the same room with SSR off, then on; 29:13 the source card.

## Flags

- **c3-why, 8:35 and 8:42** — **2** (and 1). The inset is titled "Hi-Z level 0 · R32Float · 550 × 540" and the readout
  says "The trace of pixel (262, 316)", rows "Iteration 1 / 35", "Level 0", "Cell", "Cell's nearest depth", "Ray's
  depth", "t at the cell's depth", "t at the cell's edge", "Result: miss: one level up". I can see it is a trace of a
  pixel, but I cannot say what "Hi-Z" or "a level" is, or why the counter says 35 when the footer speaks of testing
  every pixel; the 8:42 still shows a different pixel and "6 / 21". The main subject (the ray) is a dashed yellow line
  over a grey depth image; the readout competes with it. (n3, n8)
- **c3-skip, 10:44** — **1, 3**: the still is a dark chart with axes, columns along the bottom, a tiny P dot at the top
  left and no ray. What the chart is about is not visible; the ray the caption names is absent. (Fixed: the ray is
  drawn from the layout sentences on; n2.)
- **c3-max, 9:42** — **2**: the height field is clear, but the field has no label saying what its columns are; the
  inset the storyboard also sets is not visible. The code panel's title "Downsample and the depth pyramid" is the
  only text. (n10)
- **c4-screen, 13:05** — **1, 3**: a grey height field of the room with a very short magenta segment at P; the subject
  (the screen-space ray and its t) is tiny; I cannot see a t or the ray leaving the screen; the caption (not shown to
  me) would have to carry it. (n18)
- **c4-exits, 16:57** — **5**: between 16:25 (the cross-section of the spout ray) and 16:57 the pixel title and the
  chart change; I cannot tell from the stills alone whether the row is a new pixel or the same one after a step; the
  readout switches to a different trace. (n4)
- **c6-resolve, 23:49** — **2**: the weight formula and the final reflection inset are readable, but the readout says
  "Pixel (300, 327): its blur level" (roughness, cone half-angle, ray's screen length, circle radius, blur level) —
  none of it is about the four taps or the weights; I cannot connect the formula to the four taps because no taps
  are drawn. (n11)
- **c8-takeaways, 28:43 vs 29:00** — **5**: the reflection is visible at 28:43 and gone at 29:00, then back; I can see
  something was switched off and on, but the stills do not show an object leaving the screen; the caption "What is off
  screen is lost" is not what the stills show. (n12)
- **Chrome, throughout** — **4 (P2)**: the top-bar eyebrow truncates the beat's headline with an ellipsis in many
  stills ("A cell can be skipped when the r…" at 10:44, "The colour is last f…" at 20:01, "The cone and the circle
  inside it, w…" at 21:22, "Back to full size, without bleeding across …" at 23:49). The chapter title, beat number
  and the still's subject labels are readable; the headline is redundant with the caption and the docs. Recorded as
  n21 (kept; shortening the headings would lose the claim headlines used in the docs).
- **c2-sources, 8:20; c4-sources, 17:14; c5-sources, 21:05; c6-sources, 24:40; c7-sources, 27:42** — **4**: the
  "Where to read" card shows only six entries although the chapter's reading list is longer (10, 13, 10, 14, 7);
  e.g. c7's card stops after "ssr-blend" and never shows the BRDF entry the narration names. This is the lab's card
  height limit; the fix is to list the six entries that fit on the beat, keeping the full list in the chapter heading.
  (n16)

## Comparison with the sentences

- **c1-adds:** the stills show the room with the floor black, then the reflections; the sentence "with the sky's
  reflection off it is black" now matches. **c1-problem:** the sky in the floor matches "can only reflect the sky".
  Good.
- **c2-pack:** the best-fit chart, the shortened-normal arrow and the cube match "scales the normal until it touches a
  cube", "shortens the normal", "the length that points closest". **c2-geonormal:** the two extrapolation charts match
  "predicts what the centre's depth would be", "keeps the side whose prediction is closer". Good.
- **c3-field:** the height field matches "raise every texel into a column"; the columns' height vs depth is visible in
  motion; a still only shows the risen field. Good.
- **c4-climb/c4-hit:** the cross-section with the lit cell, the ray and the two t labels matches the walk; the labels
  "leaves the cell" and "reaches the cell's depth (off the chart)" are the two comparisons the sentences name. Good.
- **c5-validity:** the fade chart + "peak 0.58, at 0.07" + P's mark and the readout rows (on screen/sky, back face,
  confidence, margins, fade, validity) match the terms; **c5-where:** the last-frame inset with the reprojected point
  and "turned 12°: 21 texels from now; read: texel (229, 289)" matches "finds where the hit point was a frame ago".
  Good.
- **c6-chain:** the ssrColor mip inset at level 1/3/0.15 matches "a chain of copies"; **c6-filter:** the mips inset
  matches; **c6-resolve:** see n11 (the formula and final image match, the taps do not).
- **c7-before/c7-blend:** the sky in the floor and its replacement by the room match the blend; **c7-cost:** the
  performance panel's rows match "the trace and the resolve are the costliest" (scene 5.04 ms; resolve 0.11; trace
  0.10; filter 0.03; downsample 0.03; hiz 0.02). Good.

## Summary

Most stills are readable and have one subject: the worked pixel P is outlined on screen and in the insets, the
charts and readouts sit beside the room, and each beat's change is visible. The flags that remain are the ones
recorded as kept: the c3-why Hi-Z inset and step counter before the term is taught (n8), the c3-max field without a
label or the Hi-Z resource view (n10), the c4-screen t/ray prominence (n18), the c6-resolve taps (n11), the c8
off-screen visual (n12), and the long source cards and truncated eyebrows (n16, n21). The c3-skip missing ray, the
c4-exits pixel switch and the c1 black-floor reason were fixed in the storyboard or narration.
