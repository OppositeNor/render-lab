# Cold-listener review (2026-12-24; en and zh-CN, fresh)

No subagents were available (all eight team slots held by the story agents), so this is a fresh separate pass over
the listener material: the narration as heard, one sentence per line under its beat, with bracketed notes of what is
on screen while it is said, and the listener card. I read the English material (348 sentences) first and then the
Chinese material (348 sentences), marking only what a listener hearing each sentence once would trip on before
checking the storyboard and the paper; the fixes were verified afterwards. The current listener card is the one in
`story/outline.md` (a graphics programmer who has written a physically based renderer; hears each sentence once;
terms defined where first said: candidate, source PDF, target PDF (p̂), RIS weight, W, reservoir, M, combining
reservoirs, temporal and spatial reuse, visibility reuse, bias, unbiased weight (m, Z)). Flags use the review's
kinds 1 (a term with no referent), 2 (a term not yet defined), 3 (re-parse), 4 (a fact with no reason), 5 (a picture
that teaches a wrong model), 6 (a missing step or an unexplained change).

## English

| Beat | Where | Kind | What the listener tripped on | Fix |
|---|---|---|---|---|
| c1-problem | "The paper's problem shows up in a room like this one." / "It is lit by sixty-four small lights" | 5 / 6 | The listener cannot tell whether 64 is the paper's scale or the demonstration's; the paper's problem is millions of lights. | "in a demonstration room"; the README and research record the paper's 11,000–3.4 million vs the lab's 64. |
| c1-solution | "keeps one guess, chosen in proportion to its estimate" | 6 | Heard as the RIS rule; but c2-ris-math then says "picked with a chance in proportion to its weight", and the weight has p in the denominator. The overview rule was wrong, or at best incomplete. | "chosen by its estimate divided by the chance it was drawn". |
| c1-solution | "Only the guesses a pixel finally keeps cost shadow rays" | 6 | The unbiased version later adds one shadow ray per neighbour (c6-alg6, c7-methods); the "only" is the biased path's rule. | Kept as the overview's shadow-ray budget: c6-alg6 and c7-methods name the unbiased extra rays, and the sentence says "the rays per pixel stay few" (true of both). Recorded in `notes.md` n61. |
| c1-map-loop | View 2 and the readout "P across frames: M after visibility …, W after visibility …" while the sentence says only "Each frame keeps the reservoirs it ends with" | 2 / 4 | M and W both appear on screen before they are taught; "visibility" is a term from chapter 5; the pale-blue image is not explained. | Readout hidden (`panelHidden`); new sentence "This view shows M, how many candidates each pixel's reservoir stands for." M is defined; W is taught in c2-toy/c3-alg3. |
| c2-ris | The readout shows W = (1/p̂(y))·(1/M)Σw and rows of weights while the listener is only learning what a candidate is | 2 / 4 | W, w and M are all on screen before their beats; the panel competes with "These samples are called candidates". | `panelHidden`; the room and P's candidate lines carry the sentence; c2-ris-math builds w, the pick and W next. |
| c2-ris-question | "So for a single p, the best choice would follow …" | 2 / 3 | "a single p" has no referent: p has been the probability a sample was drawn with; "best choice" of what is delayed. | "So the best p would follow what each light sample brings to P." |
| c2-toy | "So W needs both, the sum of the weights, over the count M, over the kept candidate's target" | 3 | Three "over"s in a row re-parse twice: (Σw/M)/p̂ or Σw/(M/p̂); the formula card shows the grouping, but the ear does not. | "the sum of the weights divided by the count M and by the kept candidate's target." |
| c2-ris-more | "And the target ignores shadows, so a kept candidate may still be hidden from P" over a green/red view first seen here | 2 / 4 | The view's red and green have no answer yet ("what are the red pixels?"); the sentence is about the target, not the colours. | Split: "This view marks the sample each pixel kept, green where P sees it and red where it does not." then "The target ignores shadows, so a kept candidate may still be hidden from P." |
| c2-wrs-stream | "one by one, the other five candidates pass…" then "And two reservoirs can be merged into one… Its count is the two counts added, sixteen here." | 1 / 6 | The first eight candidates make one reservoir; the second reservoir the merge needs, and its eight candidates, were never mentioned — "sixteen here" came from nowhere. | New sentence before the merge: "P's next eight candidates fill a second reservoir." (8 + 8 = 16, the lab's example). |
| c3-store | W and M views | 2 | "This view shows W instead, which is larger where…" does not say brighter is larger; "this one shows M, thirty-two…" does not say what the colours mean or their range. | "brighter where W is larger"; "This is the M view again, deeper blue for more candidates, on a log scale from one to a thousand or more." + "Every lit pixel reads thirty-two, one for each candidate it drew." |
| c3-params-sky | "The lab's room has no ceiling, so its sky lights the room from above" with two big dark noisy patches on the walls; "In this view…" | 2 / 4 | The dark patches look like a fault; and "In this view" does not recall which view has returned. | "The trees in that sky shade parts of the walls."; "In this view of each pixel's light, pixels whose sample is on the sky are blue." |
| c4-combine-math | "Times M, P's own reservoir gets back exactly its sum of weights, because W divided that sum by M" | 4 / 3 | Why did the target disappear too? W = Σw/(M·p̂), so p̂·W·M = Σw; the given reason names only M. | "…because W divided that sum by M and by P's target." |
| c4-test | At "Here the skipped neighbours are drawn in red": the readout said "12 of 12 neighbours combined" and no neighbour was red | 6 | The sentence's subject was not on screen; the camera float had carried P off the edge. | Restored the two camera glides and the P move (pickV 0.64 → 0.66) on the sentence; stills verified: 8 of 12 and red neighbours while the test is on, then all combined when it is lifted. |
| c5-temporal | The readout "M after visibility 32 / W after visibility 0.0000 / M after temporal reuse 32 / W after temporal reuse 0.0000" while the beat says the reservoir is borrowed | 2 / 4 | "Visibility" is not taught until the next beat; and P's own sample was hidden, so the readout showed no growth at all, apparently contradicting "combined…". | Readout labels are now "before temporal reuse"/"after temporal reuse"; presentation pickV 0.52 → 0.56 so P's sample is visible and M grows 32 → 64 at the first combine. |
| c5-visibility | "The reservoir still keeps M, the count of candidates it stands for." | 4 | Why keep a count when W is zero? Nothing in the sentence says what the kept count is for. | "…because later combinations still add it to their counts." |
| c6-1d | "In ReSTIR, each reservoir a pixel combines acts like the step" | 5 | "Each" says every reservoir has a zero part; some (the flat-like ones) do not. | "can act like the step". |
| c6-fix | "The paper's better weight asks, for each candidate, how likely its own distribution was to produce the sample" | 3 | Whose chance is in the numerator, and for which candidate? The sentence reads as if every candidate's weight is recomputed; the kept one's own chance is what m(x_z) uses. | "asks, for the kept candidate, how likely its own distribution was to produce the sample." |
| c7-reference | The image suddenly goes noisy at "That an average of independent, unbiased estimates settles…" | 4 | The average restarts; the narration never says so, so the noise looks like a regression right after "enough frames leave almost no noise". | New sentence "Watch the average start over." before the SLLN sentence; the restart cue sits on it. |
| c2-denoise | "Denoisers blur the noisy colours" | 6 | The paper's denoisers are filters (NL-means, bilateral, learned); "blur" is only one family, and the sentence's point is orthogonal post-process filtering. | "filter the noisy colours". |
| c8-paper | "where hidden surfaces come into view, where the lighting changes sharply, and where lights move fast" | 6 | The paper's §8.1 list has four conditions; high geometric complexity is missing from the list, which says "most". | "…where the geometry is complex, and where lights move fast." |

### Flags answered by the picture or by the next sentence (kept)

- c4-combine-math "that chance is the chance that the neighbour's reservoir kept it": recalled from the toy as a
  distribution, and the next two sentences ("No one recorded that chance… W is one over it") make it a chance, not an
  event; kept.
- c6-1d "The paper writes this as on average, W is one over the chance, times the share of the candidates that could
  produce the sample": dense, but the formula card E[W | y] = (1/p(y))·(|Z(y)|/M) is on screen as it is said; kept.
- c2-ris-math "RIS is unbiased… however many candidates it draws": the positive-support condition is not spoken; the
  construction (p by power over all emitters, p̂ = unshadowed ρ·Le·G > 0 wherever f > 0) holds, and the toy shows
  unbiasedness as an average; kept.
- c2-toy "W does one more job": the next sentence names it; kept.
- c2-is-math "One more idea from importance sampling comes back later in the paper": the handoff is c6-fix; kept.
- c3-params-power "Once what it keeps falls below the average, its own column has a gap…": the canvas shows the
  remainder and the column while it is said; kept.
- c7-methods "the panel… each pass's time": on the recording machine with timestamp queries the panel lists the
  ReSTIR passes; the llvmpipe validation stills did not at one frame (environment note in `facts-2026-12-24.md`);
  kept.
- c1-solution's shadow-ray sentence: kept as above.

## 中文

| 位置 | 原句 / 卡住的地方 | 类型 | 修改 |
|---|---|---|---|
| c1-problem | "在这样一个房间里就能看到" / "六十四盏小灯" | 5/6 | 听者分不清 64 是论文的规模还是演示；改为"在这个演示房间里就能看到"。论文的 11,000–340 万盏灯记录在 README/研究中。 |
| c1-solution | "按这些估计的比例，留下一个猜测" | 6 | 与后面"按权重的比例"冲突，权重还要除以抽中概率；改为"按估计除以抽中它的机会，留下一个猜测"。 |
| c1-map-loop | 画面出现 M/W 读数与蓝色视图，旁白只说"每一帧都保存它最后得到的 reservoir" | 2/4 | M、W 尚未讲，读数里还有"可见性"；隐藏读数（`panelHidden`），新增"这个视图显示 M，也就是每个像素的 reservoir 代表的候选数。" |
| c2-ris | 读数里出现 W 公式与 M、w，旁白还只在讲候选 | 2/4 | 隐藏读数；下一拍 c2-ris-math 再建 w、挑选与 W。 |
| c2-ris-question | "所以对单个的 p 来说，最好的选择……" | 2/3 | "单个的 p"没有指代；改为"所以最好的 p 应该贴近每个光源样本带给 P 的光。" |
| c2-ris-more | 绿/红视图首次出现，旁白只说"目标不考虑阴影" | 2/4 | 拆为两句："这个视图标出每个像素留下的样本，P 能看到的是绿色，看不到的是红色。" + "目标不考虑阴影，所以留下的候选仍可能被挡住，照不到 P。" |
| c2-wrs-stream | 前八个候选流完，忽然"两个 reservoir 合并""这里是十六" | 1/6 | 在合并前加一句："P 接下来的八个候选装进第二个 reservoir。"（8+8=16，实验室的例子）。 |
| c3-store | W、M 两个视图的颜色含义与范围未说 | 2 | "越亮表示 W 越大"；"M 视图又出现了，蓝色越深表示候选越多，用的是从一到一千的对数刻度。" + "每个受光像素都是三十二，因为每抽到一个候选，M 就加一。" |
| c3-params-sky | 墙上的大块黑色噪点；"在这个视图里"未说明是哪个视图 | 2/4 | "天空里的树在墙上投下暗影。"；"这个视图显示每个像素的样本在哪盏灯上，样本落在天空上的像素为蓝色。" |
| c4-combine-math | "因为 W 当初把这个和除以了 M" | 4/3 | 目标也抵消了；补成"也除以了 P 处的目标"。 |
| c4-test | 念到"这里被跳过的邻居画成红色"时，读数却是"12 个邻居全部合并"、没有红点 | 6 | 恢复两次镜头 glide 与 P 的移动（pickV 0.64→0.66）；静帧已核：测试开着时 8/12 与红点，关掉后全部合并。 |
| c5-temporal | 读数"可见性之后的 M/W"在可见性复用之前出现；P 的样本被挡住，读数 32→32、W=0 | 2/4 | 读数改为"时间复用之前/之后"；演示的 P 改到可见位置（pickV 0.52→0.56），M 32→64（第一次合并）。 |
| c5-visibility | "reservoir 仍保留 M" | 4 | 补原因："因为后面合并时还要把这个数加进去。" |
| c6-1d | "像素合并的每一个 reservoir 都像这个阶跃分布" | 5 | 改为"都可能像这个阶跃分布"。 |
| c6-fix | "它对每个候选都问一句……" | 3 | 改为"问的是留下的那个候选自己的分布产生这个样本的概率有多大。" |
| c7-reference | 平均值忽然重新变噪，旁白未说要重来 | 4 | 在 SLLN 前加"看这个平均值重新开始。" |
| c2-denoise | "模糊带噪点的颜色" | 6 | 论文的降噪器是滤波器（NL-means、双边、学习式）；改为"对带噪点的颜色做滤波"。 |
| c8-paper | 局限列了三条，缺"几何复杂" | 6 | 补"几何复杂的地方"。 |

中文里由画面/下一句回答、保留的：c4-combine-math 的"邻居的 reservoir 留下它的机会"（下一拍说没人记录、W 是它的
倒数）；c6-1d 的公式句（公式卡同时显示）；c2-ris-math 的"无论抽多少候选都无偏"（构造满足支撑条件，toy 说明平均
意义）；c1-solution 的"只有最终留下的猜测才需要阴影光线"（概述用，c6/c7 补无偏版的额外光线）；c2-toy 的"W 还有
一个作用"（下一句说明）；c2-is-math 的"后面会再用到"（c6-fix）；c7-methods 的面板（录制机有时间戳时列出 ReSTIR 通道）。
其余段落从头听一遍未再卡住。

## Result

Flags of kinds 1, 2, 3, 6 are all fixed or answered; kinds 4 and 5 are fixed or answered by the sentence or picture
(recorded above). The remaining two kept items (c1-solution's shadow-ray overview, c7-methods' panel on the
software-renderer still) are recorded in `notes.md` (n61, n93) with reasons. The language-only pass is in
`native-2026-12-24.md`.
