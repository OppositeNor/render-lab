# Cold-viewer review (2026-12-24; current stills, no narration)

No subagents were available (all eight team slots held by the story agents), so this is a separate stills-only pass.
Material: the current 64 beat-midpoint stills (`packages/paper_restir_narration/build/video/en/snapshots/`, rendered
2026-12-24 from the edited timeline except where noted) plus 50 targeted extra stills for the animated beats where the
midpoint could hide the change (the two view changes, the M/W views, c4-test, c6-1d/c6-fix, c7-methods/reference,
c8-paper). Stills were read in beat order with the listener card only; the narration was opened afterwards to answer
each flag. Flags use kinds 1 (no named subject), 2 (an object/mark the stranger cannot name), 3 (a change with no
narration), 4 (a narration with no visible change), 5 (a picture that teaches a wrong model). A still with no flag is
described in one line: what a stranger could say about it, naming the objects visible. All fixes below are in the
current storyboard; the post-fix stills for the changed beats are in the "Post-fix check" section.

## Still-by-still

| Beat | Still shows (stranger's sentence) | Flag and answer |
|---|---|---|
| c1-paper | A dark card with the paper's title, its six authors, and "ACM Transactions on Graphics 39(4), July 2020". | None. |
| c1-problem | The study room (red left wall, pale back wall, teal right wall, sphere, teapot, blue box, 64 white lights), extremely noisy; "P" labelled on the floor with a line to one light. | None now: the 64 lights are the demonstration room's (narration changed to "in a demonstration room"); the line is a pixel's guess. |
| c1-solution | The same room, still noisy; caption about the guesses a pixel keeps. | Overview: the sentence's "guesses" and "shadow rays" are not drawn (no P/line at this frame). Kept as the overview beat: the room's noise is the thing being fixed; P, candidates and the shadow ray are drawn in c1-c-stream/c3-alg3/c5-visibility. |
| c1-contributions | A card "Contributions" with four lines: Streaming RIS; Spatiotemporal reuse; where reuse biases RIS and a weight that removes the bias; a GPU implementation, biased and unbiased. | None. |
| c1-c-stream | The room with P and the candidate lines; the caption names the one tiny record. | The record itself is not drawn; the kept candidate's line stands for it, and its fields are shown in c3-alg3/c3-store. Kept (overview; the reservoir is defined here). |
| c1-c-reuse | The room from near P, with lines to lights; the spatial demo's neighbours appear as the range grows. | None; the neighbourhood is drawn. |
| c1-c-unbiased | The room; the image changes as the unbiased version is switched on. | Overview: "bias" and "a weight" are not drawn separately; the close-ups are c6-1d/c6-fix. Kept (overview). |
| c1-c-gpu | The room; the image changes between the biased and unbiased forms. | Overview; no flag. |
| c1-map | The room; the image changes stage by stage; caption about drawing guesses and keeping one. | The pass names are not written on the room; the image changes at each stage and the passes were named in order. Kept (overview; each pass has its own beat/chapter). |
| c1-map-loop | P's pale-blue M view (before the fix: M/W/visibility readout). | **Fixed (kind 2/4):** the readout with M/W/visibility was removed; the M view is now named in the narration ("This view shows M, how many candidates each pixel's reservoir stands for."). |
| c1-teach | The room; the image; caption about weighted reservoir sampling. | Overview; no flag. |
| c1-sources | The chapter-1 reading card: Abstract and five Introduction entries, with page numbers and a line each. | None (entries fit). |
| c2-others | The related-work diagram: Foundations (Talbot 2005, Chao 1982) built into ReSTIR; Other approaches compared with it. | None; the "Other approaches" block is the subject. |
| c2-many | The same diagram, "Many-light sampling, light hierarchies" highlighted. | None; the highlighted label is the subject. |
| c2-tiled | The same diagram, "Tiled shading" highlighted. | None. |
| c2-paths | The same diagram, "Path reuse" highlighted. | None. |
| c2-denoise | The same diagram, "Denoisers" highlighted. | None. |
| c2-foundations | The same diagram, Foundations box highlighted. | None. |
| c2-is | The room; P on the floor at right with a line to a light; caption "Take one pixel, P". | None; P and the line are visible. |
| c2-is-math | A chart: bars f and p for 24 lights, the selected bar teal; f(x)/p(x) = 0.191/0.0389 = 4.93 at right; a line of estimates with Σf. | None; the bars, the selected bar and the formula are legible. |
| c2-ris-question | Bars p̂ and p (both gold), "each bar is one of the lights"; a faint Σ at right. | **Flag (kind 2, answered by the formula/caption):** at the midpoint the Σp̂/Σp=1 labels are faint/not readable; the formula card and the next caption ("The target need not add up to one") carry it. The extra frame 39700 shows sums at full strength; kept, no change (the target and p bars are on screen; the sums appear as the sentence says). |
| c2-ris | The room, P, candidate lines; the panel showed W's formula and rows of weights before W is taught. | **Fixed (kind 2/4):** panel hidden in c2-ris; the room and P's candidate lines carry "these samples are called candidates". |
| c2-ris-math | A table of x₁…x₈ with p̂, p, w and bars; w = p̂/p at right; the chosen x₅ outlined; a pick bar with u and y = x₅. | None; every number and the formula are legible. |
| c2-toy | A 2×2 grid of the A/B draws (9/16, 3/16, 3/16, 1/16); a table p, p̂, w; the current estimate 1·(12+12)/2 = 12; a number line 0–12 with three estimates. | None. |
| c2-ris-more | The green/red visibility view first seen here; the performance panel at right. | **Fixed (kind 2):** split — "This view marks the sample each pixel kept, green where P sees it and red where it does not." then the target/shadows sentence. The performance panel is the cost panel for "the cost rises too". |
| c2-wrs | The room with P and candidate lines; the pseudo-code panel of streaming RIS. | None; the code panel is the subject ("RIS keeps every candidate"). |
| c2-wrs-stream | Eight candidate cards on a stream; the reservoir record (kept x₂, sum 2.91, count 2); w₂/w_sum = 0.67; the u bar. | **Fixed (kind 1/6):** the second reservoir and its eight candidates were not in the narration; new line "P's next eight candidates fill a second reservoir." The record briefly shows two overlapping x₂ names during the replacement; see "Kept/observed" below. |
| c2-sources | Chapter-2 reading card: five Section-7 entries and Eq. 3. | **Lab limitation:** the card clips the remaining entries (Eq. 4, 5, 6, ris-unbiased, ris-converges, reservoir-history, wrs, eq9, alg2); recorded n90. |
| c3-alg3 | The room with P/candidate lines and the streaming-RIS pseudo-code; the W line highlighted. | None; the code lines and highlights match the sentences. |
| c3-store | The light view (colours per light), then W (greyscale), then M (pale blue, and a flat field at 32). | **Fixed (kind 2 + colour ambiguity):** W is now "brighter where W is larger"; M is "the M view again, deeper blue for more candidates, on a log scale from one to a thousand or more"; the palette no longer uses near-black or blue for the 64 lights, so the sky's blue and the light colours separate (see Post-fix check). The readout is hidden, so the value 32 is spoken, not displayed (kept, n214); the flat field shows every pixel the same count. |
| c3-params | The room with P and thirty-two candidate lines. | None. |
| c3-params-power | The alias table: a strip of the 24 lights' shares; 24 columns of own light and alias, with callouts "its alias"/"its own light"; caption "gap is called that column's alias." | None. |
| c3-params-sky | The room with the sky above the walls and two large dark noisy patches on the walls. | **Fixed (kind 2):** "The trees in that sky shade parts of the walls." explains the patches; "In this view of each pixel's light…" recalls the view. In view 1 (extra frames) the old hash colours made near-black and blue light patches that competed with the sky's blue; the palette fix makes sky-blue distinct. |
| c3-params-target | The room with P and candidate lines; caption "the work still grows with every candidate." | None. |
| c3-sources | Chapter-3 reading card: Alg. 3, four Section-5 entries and Section 3.1. | None; fits. |
| c4-combine | The room with P and the combine pseudo-code panel. | None; the code is the subject. |
| c4-combine-math | P's reservoir (kept ℓ₅, W 18.1, count 32) and Q's (kept ℓ₂₂, W 2.93, count 32); w = p̂_P(y)·W; p̂_P(y_P)·W_P·M_P = 0.187·18.1·32 = 108.1 = Σw. | None; the formula and numbers are legible. |
| c4-neighbours | P, three of five neighbours combined, lines from P to the neighbours and on to their samples; the readout lists p̂×W×M rows, weight sum, M after the round 128, W. | None. |
| c4-rounds | The room; a cleaner image; caption "A single round already removes much of the noise." | None. |
| c4-rounds-tree | A tree of k=5 rounds: M=32 leaves, round 1 k·M=160, round 2 k²·M=800. | None. |
| c4-rounds-m | The M view (pale blue, then deeper blue as M grows). | **Fixed (kind 2):** "This is the M view again, now showing counts far larger than the thirty-two each pixel drew." |
| c4-rounds-reach | A log plot: "if every neighbour were new" (straight) and "the pixels actually reached" (bending down) against rounds. | None. |
| c4-test | P near the box edge, 12 neighbours; at "Here the skipped neighbours are drawn in red." the readout said 12 of 12 and no red. | **Fixed (kind 3/6):** restored camera glides and the P move; post-fix frame 33920 shows 6 of 12 with red skipped neighbours; frame 34250 after the test lifts shows 8 of 12 and no red. |
| c4-sources | Chapter-4 reading card: six entries (combine through spatial). | **Lab limitation:** clips spatial-passes and geometry-test (n91). |
| c5-temporal | The room with P and a red shadow ray; the readout showed M/W "after visibility" 32/0 and 32/0. | **Fixed (kind 2/4):** labels are now "before/after temporal reuse"; P moved to a visible sample so M grows 32 → 64 at the first combine (frame 35100). |
| c5-temporal-math | A plot of M against frame: "without a limit", M₉₀ = 2880, and the clamp line. | None. |
| c5-dynamic | The room with the moving lights; the readout M 32 → 256, W rising; a yellow shadow ray to the sample. | None. |
| c5-visibility | The green/red view: green visible samples, red hidden; the readout; caption "green pixels kept a visible sample". | None; the colours are explained here and first explained in c2-ris-more. |
| c5-alg5 | The room; the image changes stage by stage; caption about the passes in order. | Kept: the pass names are not written on the room; the stage-by-stage image and the earlier beats carry the order (as c1-map). |
| c5-sources | Chapter-5 reading card: five entries. | None; fits. |
| c6-source | The room with P; the readout "0 of 5 neighbours combined", P's own row, weight sum 0.501, M 32, W 0.059. | None. |
| c6-source-math | Q's and P's bars; Q's sample ℓ₂₂; p_Q = 0.317, W_Q = 3.16. | None. |
| c6-1d | The Fig. 7 plot: p̂ ramp, p₁, p₂ step, thick 1/p_RIS, thin W̄; marker; later |Z| = 10/20 and W̄·p = 1.10/2.27 = 0.48. | None; curves, marker and readout legible. |
| c6-fix | The same plot with W = Σw/(|Z|·p̂), |Z| = 2, M = 4; both lines together; near-zero step noisy; then the balance-heuristic formula and the lines together. | None. |
| c6-alg6 | The room with P and the pseudo-code panel; the Z loop highlighted. | None. |
| c6-sources | Chapter-6 reading card: six entries. | **Lab limitation:** clips naive-m, eq22, talbot-cost, alg6, approx-pdf, unbiased-cost (n92). |
| c7-methods | The room with the performance panel listing the ReSTIR passes; at the snapshot the image had a transient dark patch (llvmpipe). | **Environment note:** the software renderer caught the first frames after temporal reuse was switched on; the RTX recording shows a clean image in the following sentences; the panel lists the ReSTIR passes there. Kept, no change. |
| c7-reference | The room, noise, then a settling reference; caption "That an average of independent, unbiased"; readout hidden. | **Fixed (kind 4):** "Watch the average start over." announces the restart; on the RTX recording the restarted average settles before the reference sentence. |
| c7-sources | Chapter-7 reading card: four entries. | None; fits. |
| c8-recap | The room, clean; caption about the shadow ray to the sample it kept. | None. |
| c8-paper | The room, clean; caption about gain shrinking where pixels differ. | **Fixed (kind 6):** the limits list now includes complex geometry. |
| c8-takeaways | The room, clean; caption "each pixel for the cost of only a few shadow rays." | None. |
| c8-sources | Chapter-8 reading card: three entries. | None; fits. |
| c8-references | The References card: all 11 works in APA, the paper highlighted. | None; fits (checked at 1080p). |

## Kept / observed, with reasons

- **c2-wrs-stream's kept cell** briefly shows two overlapping `x₂` names at the moment the second candidate replaces
  the first (snapshot frame 20003); the duplicate is the incoming name and the landed one during the blend, not two
  records. The extra frames around it show the single name; a P2 cosmetic, kept because the math scene's `keptField`
  animation is otherwise correct and the record reads properly after the transition. (`notes.md` n106.)
- **c1-map-loop's M view** (post-fix frame 5990) is a flat pale-blue field: M = 32 everywhere, so the view has no
  room shading; the light sprites and P's line overlay it. The sentence names M and what it counts; the colour ramp
  and the value 32 are taught in c3-store. Kept, n213.
- **c2-ris-question's Σ labels** at the midpoint are faint; the sums appear with the target's total as the sentence
  says; the formula card and following sentence carry the point. Kept, P2.
- **Overview beats** c1-solution/c1-c-stream/c1-c-unbiased/c1-map/c1-c-gpu/c5-alg5 name mechanisms that are shown in
  close-up in their own chapters; the room's changes and the earlier cards carry the overview. Kept (noted n61, n107).
- **c3-params-power and c6-alg6 code lines**: the highlighted lines match the spoken step; c6-alg6's balance-heuristic
  sentence keeps the `z` highlight because the listing has no balance-heuristic line; the canvas shows m_i(y). No flag.

## Post-fix check (stills rendered after the edits)

The 29 post-fix stills were rendered from the final English timeline on the RTX 4050 at 11:00 (frames 310, 900, 3400,
5990, 7382, 12050, 18150, 18250, 21280, 23900, 24280, 24620, 26900, 27550, 27900, 29950, 32980, 33920, 34250,
34850, 35100, 36650, 41080, 42400, 42650, 47750, 48100, 49500, 49950; `build/reviews/post/`). All 29 were looked
at. Results: c1-sources shows its six entries (the tried 7th clipped, so it was reverted; n119); c1-map-loop has no
readout and a flat pale-blue M field (n213); c2-ris's panel is hidden; c2-ris-more's green/red legend is explained
(the still's performance panel lists only the raster passes, while the old continuous RTX video at the same view
lists the ReSTIR passes; n93); c3-store's light view is bright-hued, the W view's brightness and the M view's flat
field are as described (the M value 32 is spoken, not shown; n214); c3-params-sky's trees shade the walls and view 1
separates the sky's blue from the lights; c4-test at 33920 shows 6 of 12 with **red skipped neighbours**, and at
34250 (test off) 8 of 12 with the red dots gone; c5-temporal's readout is "before/after temporal reuse" with M
32 → 64 at the first combine; c5-visibility shows M 32 → 256; c6-1d and c6-fix show the changed sentences with
their formulas; c7-reference shows noise at "Watch the average start over." (47750) and a clean reference at 48100;
c8-paper shows the view-1 palette and the limits list. The new second-reservoir sentence (s15, frames
21303-21399) follows the end of `wrsStep16` at 21303, when the second reservoir appears; 21280 is still the end of
s14. No new P0 or P1 is open. The environment-dependent items are the still-render panel at c2-ris-more (n93), the
c7-methods transient on llvmpipe, and c7-reference's slower settling on llvmpipe (n94); the RTX stills are clean.
