# Cold-listener review — English (round 1, 2026-12-24)

**Pass.** A separate self-review pass over the English narration as it is heard (the brief's subagent slots were all
held by the eight story agents: `list_agents` showed running 8/8 throughout; the `new-story` skill allows a separate
self-review pass when no reviewer is free). I read `build/review/en/chapter-1.md` … `chapter-8.md` in order, each
generated from the storyboard and the prepared timeline: the sentences one per line, `[brackets]` for what is on
screen while each is said, earlier chapters "already heard". No source, outline, or storyboard markup was consulted
while flagging (the code points in the brackets were read only as screen content).

**Listener card.** A programmer who has written a PBR forward renderer with shadow maps and compute passes. They
hear each sentence once, at speaking speed, and cannot scroll back. Terms the story defines where it first says them;
terms the listener already knows: GPU pipeline, depth, sampling, microfacet BRDFs, punctual lights.

**How to read the flags.** Kinds: 1 lost what a word refers to; 2 met a term not defined, or defined too long ago;
3 had to re-parse; 4 heard a fact with no reason; 5 heard two or more new ideas at once; 6 lost the thread. I do not
judge correctness and do not suggest rewrites. A constant the narration states as the engine's choice is not flagged.

## Chapter 1 — Where SSR runs

- **"A metal floor shows..."** — kinds **4, 6**. A metal floor "with nothing to reflect" is black: but the room is
  right there and the next beat says the floor "can only reflect the sky". What is there nothing of? I lost the
  reason for the black floor, and the next beat's sky contradicts "nothing". (Fixed: "with the sky's reflection off".)
- Remaining sentences: clear. The five passes, the history loop (a resource kept across frames), and the settings
  read as one chain. "The fade-in, which defaults to fifteen hundredths" and "the fade-out, which defaults to two"
  are easy to hold; "the depth tolerance is half a unit" is a constant stated as Godot's.
- **Understood:** SSR blends what is on screen into the floor; it runs as five compute passes before the opaque pass;
  last frame's colour closes a loop; it is off by default and gated to Forward+.
- **Still ask:** "a quarter of the screen's pixels" — quarter of the pixels or half each side? The next chapter says
  half width and height, so it lands.

## Chapter 2 — Depth, normals, and one thread per pixel

- No kind 1, 2, 3 or 6 flags. The packing sequence (cube, shorten, best length, table) is a clean chain: each sentence
  starts from the previous one's end. "The alpha byte also has to mark moving objects" — the purpose is answered by the
  next sentence (its alpha lands in the upper half). "From each side's two depths, it predicts what the centre's depth
  would be if the surface continued in a straight line" is dense but resolved by "It keeps the side whose prediction is
  closer to the centre's real depth".
- **Understood:** the pre-pass writes depth and a normal-roughness buffer; the normal is packed as a best-fit length per
  direction, the roughness in the alpha with a dynamic flag; all SSR passes are 8×8 compute passes at half size; depth
  gives back a view-space point; a geometric normal comes from neighbouring depths.
- **Still ask:** "the real one" and "the true normal" (chapter 4) — are these two names for the same normal? I took
  them to be the surface's own (geometric) normal, but the noun changes.

## Chapter 3 — The depth pyramid

- **"For this example, P moves..."** — kinds **1, 6**. P was introduced as one floor pixel; can a pixel move? Is this
  the same P or a new one? "This new P" in the next sentence made me re-read. (Fixed: "we move P".)
- **"Suppose P, the floor pixel..."** — kinds **2, 4** (screen). The bracket announces a `Hi-Z level 0` inset and a
  readout with "Step 1 / 35", "Level 0", "Result: miss: one level up" before I have heard what Hi-Z, a level, or a hit
  is. The words say a ray testing every pixel would need hundreds of steps; on screen the step counter starts at 1 of
  35 and the inset already says Hi-Z level 0. I could not tell whether the trace shown is the wasteful one or the
  pyramid one. (Kept as n8: the visual is the Hi-Z stepper; the narration is the hypothesis; the linear walk was not
  built.)
- The cross-section layout ("Left to right is the distance along the ray", "Up is reversed depth") is clear once the
  ray is visible; the "far below the ray" sentence only works if I can see the ray (the picture had hidden it; fixed,
  n2).
- **Understood:** one pixel per step would be too many; each pyramid level keeps the nearest of four; levels halve
  until a side is one, with an extra row/column for odd sizes; a cell can be skipped when the ray leaves it before its
  nearest depth.
- **Still ask:** "a hundred and twenty-six lengths for each direction of a 1024-by-1024 grid" — why so many? I did not
  need the number to follow, and it is stated as Godot's table.

## Chapter 4 — Marching the ray

- **"Then it pushes the start..."** — kinds **3, 4**. I had just been told the trace reflects the view direction about
  the stored normal; "Then" made the push come after the reflection, and I could not see why a push after choosing the
  direction would stop self-hits. (The source pushes first; fixed: "It also pushes".)
- **"It also ends when the ray leaves..."** — kind **1**. Which ray? P's ray just ended on the teapot's body two
  sentences ago; now "the ray" leaves the screen, and the picture changes to another pixel. I did not know whether this
  was still P. (Fixed: "a ray leaves the screen".)
- The climb/drop walk of the spout pixel is followable: "The next three cells, on levels one, two, and three, are
  misses too, so the ray climbs to level four"; the level-by-level list then matches the picture. "Above level zero, a
  hit only says that the cell may hold a surface" is the key sentence that makes the descent make sense.
- **Understood:** the ray starts biased off the surface (and bounced if it points into it); its screen-space line has
  depth change 1 per t; the loop tests a cell per iteration, climbs on a miss, descends on a hit, and only trusts a
  level-0 hit inside the depth tolerance; it stops on 64 steps, off-screen, or a level-0 hit; the slowest lane sets the
  group's time.
- **Still ask:** "The ray stays where it is, without jumping" at level four — why does it not jump on a hit but does on
  a miss? The next sentence answers it (it descends to test smaller cells at the same spot).

## Chapter 5 — Is it a hit, and what colour

- **"A hit whose colour..."** — kinds **1, 3**. The heard text begins with a stray `}` before the sentence ("}A hit whose
  colour…"); I could not parse it. (Fixed: the extra brace in the margin cue was removed.)
- **"So SSR never covers more than..."** — kind **1**. "the sky's reflection under it" — under what? Under SSR? Under
  the floor? I had to re-parse. (Fixed: "of the sky's reflection".)
- The validity terms multiply in an order I could follow: on screen/sky, back-face, confidence squared, margin, fades.
  "The two-pixel limit is Godot's choice" is a clean way to state an unexplained constant. The fade product peak (0.58
  at 0.07) is a fact; I did not question it.
- **Understood:** validity is a product written into alpha; confidence falls with the end-to-surface gap and is squared;
  a margin fades last frame's edge; the fades never reach one; the colour is last frame's at the reprojected point
  (camera only), so moved objects lag and newly visible surfaces read the wrong colour; reflections of reflections
  build; the colour is compressed before the blur and uncompressed at the resolve.
- **Still ask:** "Later passes weight the reflection by the validity" — which passes? The blur and the resolve are
  named later; at this point I took it as "the rest of the frame".

## Chapter 6 — Blurring by roughness

- No kind 1, 2, 3 or 6 flags. The cone → circle → mip level chain is clear; the formula is read out in words before
  the card ("the log, base two, of one plus the radius in pixels over sixteen"). The filter's 2×2 average and 7×7
  Gaussian, invalid texels as black, the 0.2-per-level share and the level-five full count are each a single step.
- **Understood:** roughness widens a cone; the inscribed circle gives the radius; the radius maps to a mip level (16
  pixels → level 1; long rays lower it); each level blurs the one before; invalid texels darken less at low levels;
  the resolve reads four half-size taps at their own levels with depth/normal/roughness weights, un-compresses, and
  normalises; at full size the opaque pass does the level pick and un-compression itself.
- **Still ask:** "the largest circle that fits inside the cone gives the blur radius" — a circle in what plane? The
  cross-section picture showed it; I accepted it as the cone's cross-section at the hit.

## Chapter 7 — Into the final image

- No kind 1, 2, 3 or 6 flags. "the floor's indirect specular light, the light it reflects from its surroundings, comes
  from the sky's reflection" defines the term in place; specular occlusion is defined before it dims; the blend is one
  sentence per step (sky × (1 − a), then + SSR, premultiplied); the 0.6–0.7 fade is called separate from chapter 5's
  fade (I remembered the 0.7 cut-off).
- "Because the scaling comes after the blend, SSR's colour counts as light arriving at the floor, the same as a
  reflection probe's" is the sentence that makes the order matter; f0 and the dielectric 0.04 are stated as defaults.
- **Understood:** what the floor had before SSR; how SSR covers it; the roughness fade; the environment BRDF and f0;
  where the cost is and what skips it.
- **Still ask:** "The trace and the resolve are the costliest of the SSR passes" — on what hardware? The panel shows the
  GPU name and the times; I read it as the lab's machine.

## Chapter 8 — The frame again

- No kind 1, 2, 3 or 6 flags. The six short beats are a clean walk back through the passes; the three takeaways each
  start from what I know: one ray per half-size pixel, last frame's colour reused, mip levels by roughness; then the
  limits: knows only depths, normals, last frame's colour; only what was on screen; off-screen lost; moved lags; fades
  cap validity at 0.58. The last sentence lands the trade.
- **Still ask:** "What is off screen is lost" — why is it lost? Because the trace can only hit surfaces the depth image
  holds; I supplied that from chapter 5. "What has moved lags a frame" — from chapter 5's camera-only reprojection; I
  remembered it.
- **Understood:** the whole frame again, and the three takeaways: the data, the computation, the trade.

## Summary

The chapter summaries match the outline's claims. After the fixes above, no flag of kinds 1, 2, 3 or 6 remains that I
would raise again; the one kind 2/4 flag left open (the c3-why Hi-Z inset and step counter) is answered by the picture
for a viewer who already knows the pyramid, but it arrives before the term is introduced — recorded as n8 and kept
because the linear-march demonstration was not built. Kinds 4/5 flags remaining are answered by the picture or by a
later sentence.
