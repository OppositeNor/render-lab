# DDGI: cold-listener and native-language reviews, English and Chinese (2026-12-24)

A fresh pass over the current ten-chapter narration after the 2026-12-09 revision and the validation edits. The
2026-12-06 listener and native-language reviews are in the ledger (`notes.md`, n1–n30); they covered the pre-revision
eleven-chapter narration, so they were re-checked where the narration changed and the tightened ear rules
(no colons or semicolons, no opening participles, one paragraph per sentence) were applied to the whole story.
No subagent was available at this delegation depth, so this is a separate self-review pass, as the skill allows;
the material is under `build/reviews/materials/`.

## Material

- `build/reviews/materials/as-heard-en.md`, `as-heard-zh-CN.md`: the current narration as heard, one sentence per
  paragraph, with `[brackets]` for what is on screen — the beat heading, the diagram labels, the callout's text on
  3D and math beats, the formula shown, the math stage, the source/references card. Callouts on 2D diagram beats are
  **not** drawn by the lab (`lab/src/ui/parts.rs:302-336`) and are not in the material; those facts are backed by
  the chapter sources and the diagrams. The 11 references fit; the c1, c2 and c7 source cards clip entries (recorded
  in the ledger as lab limitations).
- The listener card is the outline's (a graphics programmer who has written a real-time renderer with PBR; GPU
  pipeline, compute passes, depth/G-buffers, shadow maps, BRDFs, irradiance, Monte Carlo, ray tracing; terms defined
  where first said). Earlier chapters were read as already heard.
- The zh-CN pass is the same in Chinese; the English and Chinese sentence counts and headings match (`check.py`
  passes).

## Cold-listener pass, English

Flags are stated by kind: 1 lost referent, 2 undefined term, 3 re-parse, 4 fact with no reason, 5 two or more new
ideas at once, 6 lost thread. Every kind 1, 2, 3 and 6 was fixed; kinds 4 and 5 are fixed or answered by the picture.

| Beat | Sentence (first words) | Kind | What was lost | Fix |
|---|---|---|---|---|
| c1-map | "Where a ray stops, it leaves a surface point … and each surfel is shaded." | 3 | two facts in a comma chain; "and each surfel" arrives late | split: "…the paper calls a surfel. Each surfel is shaded." |
| c2-probes | "Think of thermometers hung around a room: …" | 3 | colon joins the analogy and its point | split into two sentences |
| c2-probes | "Each sphere shows it: the colour …" | 3, 1 | colon; which sphere, with the blue scene sphere in view | split; "Each probe sphere shows it."; "small spheres" for probes |
| c2-cage | "Each probe's weight is the volume of the box … so the eight weights …" | 5, 3 | two ideas in 32 words | split: weight and share; then "So the eight weights always add up to one." (the boxes are still not drawn; P2) |
| c2-oct | "Compared with a cube map, …" | 3 | opening participle | "This map distorts less than a cube map, and its borders are simpler." |
| c2-cheb | "The last foundation answers the question every shadow map asks: …" | 3 | colon before the question | split; the question is its own sentence |
| c2-cheb | "A probe asks the same question about a point: …" | 3 | colon | split |
| c2-cheb | "Variance shadow maps, by Donnelly and Lauritzen, answer from just two numbers: …" | 3 | colon | "Variance shadow maps by Donnelly and Lauritzen answer from just two numbers, the mean … and the mean of their squares." |
| c2-cheb-math | "From those two it gets their spread, sigma: …" | 3, 1 | colon; "its" after "their" | split: "…sigma. Its square is the mean square minus the squared mean." |
| c2-cheb-math | "Now put a receiver at a distance t from the probe, a point that the probe might light." | 1, 3 | the appositive attached to "probe", not "receiver"; the old n25 fix had not actually applied | "Now put a receiver, a point the probe might light, at a distance t from the probe." |
| c2-cheb-math | "For a receiver beyond the mean, … bounds that share: …" | 3 | colon before the formula | comma; the formula is said in words first and shown |
| c2-cheb-math | "The paper biases the test by the mean and the variance, as variance shadow maps do." | 4 | no reason or effect for the bias | "…, so a receiver near the mean is not hidden." |
| c3-steps | "Each frame then runs three steps over the probes: trace …" | 3 | colon and a verbless list | split: "…over the probes. The probes trace their rays, the surfels are shaded, and the results are blended in." |
| c4-surfels | "Where a ray stops, it keeps a surfel: the hit's position …" | 3 | colon | split: "…keeps a surfel. A surfel holds …" |
| c5-texel | "Each ray counts … and not at all from behind." | 1, 2 | "from behind" what? | "…and rays that face away count for nothing." |
| c5-texel | "That cosine-weighted mean, times pi, is the irradiance …" | 4 | why pi? | "The cosine weights over a hemisphere add up to pi. So that mean, times pi, is …" |
| c5-eq1 | "The texel then blends that mean into what it held: it keeps …" | 3 | colon | split: "…. It keeps a fraction alpha …" |
| c5-eq1 | "Written as the lab runs it, that is the new value equals alpha …" | 3 | "that is the new value equals" re-parses | "Written as the lab runs it, the new value equals alpha …" |
| c5-eq1 | "The panel follows this texel: its value before …" | 3 | colon | "The panel follows this texel, showing its value …" |
| c6-oct | "Folded back, the probe's tile is …" | 3 | opening participle | "The probe's tile folds back into its sphere of irradiance again." |
| c6-atlas / c6-distance | "In the irradiance atlas, brighter texels mean …" / "The distance view can show …" | 2, 4 | the blue atlases' brightness and the three distance views were shown without their reading | two sentences added: brighter = more light / farther; the view can show mean distance, mean square or spread, brighter where larger |
| c6-sources | "The layout is section three …; the distances are …" | 3 | semicolon | split |
| c7-visibility | "If X is nearer than the mean, the probe sees it; if farther, …" | 3 | semicolon; "farther" without its subject | split: "If X is nearer …, the probe sees it. If X is farther, the bound says …" |
| c7-visibility | "The probes that the sphere hides from X drop out." | 1 | which sphere? the blue sphere or a probe sphere | "…that the blue sphere hides from X drop out." |
| c7-bias | "Tested exactly at the surface, X sits … so a probe can find X …" | 3 | opening participle and comma chain | split: "At the surface itself, X sits right at the distances its probes recorded. So a probe can find X just beyond them and call it hidden." |
| c8-bounces | "With that link cut, the probes carry one bounce: sunlight off one surface, to the probe." | 3 | colon and a fragment | split: "…carry one bounce. That bounce is sunlight that goes from one surface to the probe." |
| c9-methods | "First come classic probes, and then DDGI's weights: watch …" | 3 | colon | split: "…. Watch the walls and the floor." |
| c9-reference | "Averaged over many frames while nothing moves, it settles …" | 3 | opening participle; "it" | "The path-traced image is averaged over many frames while nothing moves, and settles …" |
| c10-paper | "It rests on one assumption: the light at a point …" | 3, 1 | colon; "It" after "The authors" | "The method rests on one assumption. The light at a point …" |
| c10-paper | "Its light also lags behind sudden changes." | 1 | "Its": the assumption's or the method's? | "The method's light also lags behind sudden changes." |
| c10-takeaways | "Third, the quality is won where the probes are read: by facing …" | 3 | colon | split: "…where the probes are read. It comes from facing, visibility, and a test point moved off the surface." |
| c1-bounce, c1-problem, c2-probes | "the sphere" for the blue object beside "each sphere is one probe" | 1, 2 | the blue object and the probe spheres shared a word | "the blue sphere"; "small spheres" / "probe spheres" for probes |

**Answered by the picture, not fixed in words.** (2) "proxy shapes" in c2-proxies: the sentence says what they do
(bend a lookup and bound the light's spread) and the diagram row names "Probes with artist-placed proxies"; a graphics
programmer knows the term. (2) "With DDGI's weights" in c2-leak: the weights switch on and the leak drops in the
picture, and chapter 7 defines them; the clause itself says the invisible probes drop out. (3/4) "A probe's irradiance
below five percent … is scaled by its share of that five percent" in c7-crush: the readout's irradiance at X changes
as the reduction switches on, and the sentence gives the curve in words. (4) c9-methods' "the panel on the right
times the frame on this machine": the next four sentences use the panel; the panel is on screen. (2) In c4-spiral the
"spiral" is defined by the sentence that follows ("steps evenly in height … golden angle"); the even spread of rays is
on screen.

**Kinds 5 remaining.** None that the picture does not answer: c2-cage and the two c5/c6 additions were split into
one idea per sentence. The c6 distance views are named one at a time by the sentence as the view switches.

## Cold-listener pass, Chinese

The same flags recur in the translation; each English fix has its Chinese counterpart:

- Colons or semicolons removed at c1-map, c2-probes (2), c2-cage, c2-cheb (2), c2-cheb-math (2), c3-steps, c4-surfels,
  c5-eq1 (2), c6-sources, c7-backface, c7-visibility, c7-bias, c8-bounces, c9-methods, c10-paper, c10-takeaways; the
  sentences are split where the English was.
- c2-cheb-math: "也就是探针可能照亮的一个点" already sat after the receiver; the bias's effect is added
  ("这样落在均值附近的接收点就不会被误判为遮挡").
- c5-texel: "从背后来的完全不计" → "背向的光线不计"; the π sentence "余弦权重在整个半球上加起来是 π" added.
- c6-atlas: the two reading sentences added; c6-oct "折回去" now follows the subject.
- c7-visibility: "被球体挡住" → "被蓝色球体挡住"; "恰好落在其均值处" → "落在其均值附近".
- c1-bounce: "蓝色球体" added; the probes are already 小球 in c1-problem/c2-probes.
- c10-paper: "它依赖…" → "这个方法依赖…"; "它的光" → "这个方法的光"; c9-reference "它" → "路径追踪的图像".
- c7-bias: "判为被遮挡" → "判为遮挡".

The zh-CN check passes, and the paragraph counts match the English (233 sentences).

## Native-language reviews

**English (native pass, same text).** The rewritten sentences read as English a technical narrator would say them;
suggestions applied: "total pi" → "add up to pi" (c5-texel). Kept: "answer from just two numbers" (the two moments
are what the maps answer from; n13's fix); "the probes' rays cost the same whatever the screen's resolution" (the
paper's independence from primary visibility resolution, p4); "the method's light also lags" (clearer than "its"
though one word longer). "The paper biases the test … so a receiver near the mean is not hidden" keeps its claim and
the bias's technical sense. Habit noted: the new splits sometimes repeat a subject ("If X is farther", "The method's
light"), which the ear prefers to an ambiguous pronoun.

**Chinese (native pass, Chinese brief).** The rewritten paragraphs read as Chinese rather than as a mirror: verbs
early, one 的-modifier per noun, no stacked 的-chains in the new sentences, and one term for one thing (小球 for the
probes, 蓝色球体 for the scene object, 滞后 for lag, 滞后系数 for the dock's hysteresis label). Suggestions applied:
c1-contributions "第三，是一种探针插值方法，在几何和光照变化时依然稳健。" (n24, previously kept); c10-paper names
the method twice instead of "它"; c9-reference names the path-traced image; c7-bias "判为遮挡". Kept: 滞后系数 for
hysteresis (n8: it matches the dock label `滞后系数（α）`; 滞后 is used for lag, and the two are kept distinct by
context and the dock); "它的探针" in c7-bias (the point's probes, clear from the previous sentence). The new c6
sentences use the edition's terms (图集, 纹素, 均方, 离散程度) and read naturally. No sentence left with a colon,
semicolon or translated-sounding construction in the new material.

## Final lint (2026-12-28, after the edits)

`lint.py` reports `paper/ddgi (en): 233 sentences · median 14 words · over 25 words 1% · provenance at the end 0 ·
opening participle 0 · with ; or : 0% · 3+ commas 3% · formula first 0 · flagged 10` and `paper/ddgi (zh-CN): 233
sentences · median 25 characters · over 45 characters 7 · over 2 的 27 · with ; or : 0% · 3+ commas 5% · formula
first 0 · flagged 40`. Each flagged English sentence was read and kept as a list or an accepted long sentence: the
author-name list (c1-paper), the bounce list (c1-bounce: walls, ceiling, teapot, blue sphere), the two four-foundation
lists (c1-teach, c2-foundations), the three-item readout sentence (c5-eq1), the three distance views (c6-atlas), the
two accepted long sentences (c6-distance 27 words, c9-reference 26 words), the eight probes' three weights (c10-recap),
and the second takeaway's parenthetical (c10-takeaways). The Chinese flags are the usual long/的 thresholds (7 over 45
characters, 27 over two 的, 5% with three commas); the flagged sentences were read and judged natural for the ear, and
no colon, semicolon or translated-sounding construction was left. The English lint's hard failures are zero.

## Result

No kind 1, 2, 3 or 6 flag remains in either edition; every kind 4/5 flag is fixed or answered by the picture; the
native suggestions that kept the claims and cue words were applied. The 233-sentence English and Chinese editions
now pass the ear lint with 0 colons/semicolons and 0 opening participles in English (see the final validation).
