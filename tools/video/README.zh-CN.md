# 旁白视频构建工具

[English](README.md) | 简体中文

根据研究的故事板构建它的旁白视频：逐句测量的 Piper 旁白，一条由 `render-lab render` 逐帧录制的时间线，以及合成后带章节的
视频、字幕、文稿、源码阅读指南、审阅静帧和验证报告。

```sh
bash tools/video/setup.sh [--gpu] [--zh]                             # once: the local environment under .cache/ (--zh: the Chinese voice)
python3 tools/video/build.py --package o3de_lighting           # the English edition: narration, timeline, captions, documents
python3 tools/video/build.py --package o3de_lighting --lang zh-CN   # the Chinese edition: Chinese narration (Qwen3-TTS), text, and subtitles
python3 tools/video/build.py --package o3de_lighting --video   # also the video: rendered, muxed, and verified
python3 tools/video/build.py --all                                  # every package's narration, each in all its languages, in turn
```

查看器播放时间线及其旁白，因此构建在写出二者后即停止；`--video` 还会渲染视频文件。二者都放进该包的旁白包
`packages/<package>_narration/`，发行版单独发布它（`tools/publish_narration.py`）。

| 选项 | 作用 |
|---|---|
| （无） | 旁白、时间线、字幕和文档（旁白缓存后约 15 秒） |
| `--video` | 还渲染视频、合成、截取静帧并验证 |
| `--prepare-only` | 默认行为；为传入它的脚本而保留 |
| `--snapshots-only` | 还在包的 `build/video/<lang>/snapshots/` 中生成图示和每个节拍一张静帧 |
| `--frames A:B` | 与 `--video` 一起使用：只渲染这些帧（用于测试；不合成也不验证） |
| `--encoder auto\|nvenc\|x264` | H.264 编码器。`auto`（默认）在 FFmpeg 能够使用时（试编码一帧）使用 NVENC，即 GPU 自带的视频编码器，否则使用 x264。NVENC 以恒定量化参数 18 编码，在实验室充满噪点的画面上与 x264 的 CRF 18 相当（SSIM 0.978 对 0.977），文件约大十分之一，并把编码工作从 CPU 上移走 |
| `--jobs N` | 与 `--video` 一起使用：把视频分成 N 个帧区间并行渲染，每个区间先渲染一秒不写出的预热帧，最后不重新编码地拼接：画面与一次渲染相同，在一次渲染让 GPU 空闲时更快。每个区间约占 1.1 GB 内存，其 FFmpeg 占 1.4 GB，另占 1.7 GB 显存；6 GB 的 GPU 适合 2 |
| `--skip-render` | 与 `--video` 一起使用：重用已渲染的 `video.mp4` |
| `--verify-only` | 只检查已有的构建 |
| `--tts-device auto/cuda/cpu` | 在哪里合成新的旁白（`auto`：安装了 CUDA 包时使用 GPU） |
| `--listing-style blocks/text` | 代码面板如何绘制伪代码清单（默认 `blocks`，不论用户的设置如何） |
| `--package-dir DIR` | 当其 `video/video.json` 不在 `packages/` 中它的包里时，该文件所在的目录 |

在 RTX 4050 上完整构建 16 分钟的 O3DE 视频约需 15 分钟，几乎全部用于渲染。一次只运行一个 GPU 任务。

## 不合成语音的检查

用已经构建好的宿主程序及与之匹配的包库，以系统 Python 检查故事。这条命令不需要视频环境、语音模型、音频缓存、FFmpeg 或
GPU：

```sh
python3 tools/video/check.py --package godot_ssr --binary target/release/render-lab
python3 tools/video/check.py --package godot_ssr --lang zh-CN --json
python3 tools/video/check.py --package godot_ssr --notes   # the review notes ledger, story/reviews/notes.md: fails on an open P0 (notes.py)
```

检查读取真实的 Lamlet 文档和词汇表，检查其源码、清单和图示焦点，并请宿主程序按与播放相同的规则检查数值、动作、图像引用和
运动形状。译本还检查它与英文版的对齐。`sentence` 和 `beat` 这样的运动长度保持为符号：这项检查不测量语音，也不确定精确的
词时间、帧边界或章节预算。

为听觉而测量的旁白（new-story 的口语句子规则；只是报告，从不失败）：

```sh
python3 tools/video/lint.py --package godot_ssr [--lang zh-CN] [--json]
```

它打印该版本的数字（句子数、长度中位数、超出限制的比例）以及每个超出限制的句子，附上它在故事板中的位置和超出的项目。

一次一个节拍：

```sh
python3 tools/video/check.py --package godot_ssr --explain c1-adds [--json]
python3 tools/video/build.py --package godot_ssr --preview c1-adds --cached-audio-only
```

`--explain`（tools/video/explain.py）列出节拍的句子（显示的形式和朗读的形式），然后按源码顺序列出它的提示：每个提示的位
置、它降级成的属性、它引用的名称，以及它写入的通道（一个数值，或一个运动及其长度），每个通道都标出它从哪个提示接管。两个
提示在同一个词上设置同一个通道，使前一个永远不会显示时，它会发出警告。版本准备好之后，它还加上每个提示的帧和秒数；在此之
前它说明时间尚未测量，并且不合成任何内容。`--preview` 准备该版本，并把该节拍的静帧渲染到
`build/video/<lang>/preview/<beat>/`：开始和结束、每个提示及其前一帧、每个运动和混合结束之处，以及中点，`index.json` 说
明每张静帧为何截取。

高亮指明它的命名空间，并在继承的演示、面板、清单和记录上下文中检查：

```lamlet
${cue "key" {' panelGraph {highlightPasses {' "ssrTrace"}}}}
${cue "key" {' panelCode {highlightCode "trace" {' "edge"}}}}
${cue "key" {' panelValues recordCamera {highlightFields "CameraData" {' "worldToView"}}}}
```

`highlightCode` 同时选中它的清单。其他辅助函数把面板和记录的选择留给提示。空列表清除高亮。图、DAG 和资源面板使用图节点名
称；性能面板使用原始的计时名称（例如 `depth pre-pass`），即其显示标签翻译之前的名称。代码标签属于选中的清单；记录字段属
于 `ObjectData` 或 `CameraData`。切换清单或面板会再次检查任何继承的高亮。演示提示先把这一上下文重置为该演示的默认值，再
应用其显式字段，与播放一致。

这验证所请求的面板/清单/记录上下文，而不是某一帧是否真的显示该面板。字段辅助函数检查所指的 WGSL 结构和 `record` 选择；研
究还必须提供 `FrameContent.panel_record`，字段才会出现。目前的公开演示提供读数或不提供记录面板，因此字段归属和运行时名称
经过了测试，但它们可见的字段高亮没有公开的演示用例。二维节拍也可以在显示图示或源码卡片时保留面板设置。

裸名称（旧的 `highlight` 列表）不是高亮：时间线拒绝它。设置高亮的提示必须显示它：提示生效后，它的面板是带清单的代码面
板、图或性能面板，或者带记录的数值、声明或内存面板。否则（隐藏、知识，或没有记录的读数）没有东西绘制它，下一个高亮会在无
人看见时替换它，因此检查以 `story.highlight.unseen` 失败。空列表在没有面板时也能清除。已设置的高亮在其面板离开时保留，在
后面的提示显示一个使用者时再次检查其名称。JSON 报告以 `ok: true` 保留警告，文本检查器和构建工具会打印它们。

字符串辅助函数、生成的常量和原始 `attr` 值都经过相同的宿主检查。无效的选项和引用会报告其类别、上下文和相近的拼写。原始的
源码键和文本键也会检查。图像名称可以是发布的图像、PNG 资源，或由 `imageFrom`/`imageGraph` 创建的实例。`stop` 接受已知的
动作，即使它尚未运行。隐藏可以引用文档中后面声明的同类实例；在未激活时重复清理是有效的。未知的清理名称会失败。这一前向引
用规则只适用于清理：图像参数的更新仍然需要更早的实例。箭头和标签实例共享运行时名称。改变实例的种类需要新种类的完整几何
（标签还需要文本）；一个提示不能两次定义同一个标注。隐藏旧种类不会影响另一种类的替代者。

标题约定在把属性或翻译后的 ID 转换为字典之前检查。章节 ID 和节拍 ID 在整个版本中都必须唯一。章节编号是唯一的正整数，不必
连续。译本可以省略章节编号，或重复英文版的编号。空的故事、章节和节拍，以及不含任何朗读字母或数字的英文段落，会在语音准备
之前失败。

| 标题 | 功能属性 |
|---|---|
| 英文视频 | `title`、`subtitle`、`fps`、`width`、`height`、`locale`、`captionWidth`，以及下面的节奏属性 |
| 英文章节 | `number`、`target`、`summary`、`sources` |
| 英文节拍 | `kind`、`diagram`、`graph`、`math`、`focus`、`sources`、`hold` |
| 译本视频 | `title`、`subtitle`、`locale`、`glossary`、`captionWidth` |
| 译本章节 | `number`、`summary` |
| 译本节拍 | 文本和 ID；视觉设置来自英文版 |

英文视频声明 `fps`、`width` 和 `height`。FPS 是正整数；尺寸使用命令行的偶数尺寸限制，2 到 8192。所有数值输入都必须是有限
的；`locale` 是 `en` 或 `zh-CN`。`target`、`hold` 和节奏值非负；`target` 为零时不加入预算停顿，`hold` 为零时不加入额外停
留。秒数必须能以时间线的 FPS 放进其 64 位的帧表示。提示的项编号和记录索引是非负整数，不做小数截断。这些检查不会把研究的
数值限制在停靠栏滑块的范围内。

`captionWidth` 是整数，至少为 4 个英文字符或 3 个中文显示单位，并在平台的整数索引范围之内。检查器还会拒绝放不下实际字幕
中某个不可分割词元的宽度，以免字幕切分或音频准备失败或停滞。

重复的标题属性是错误，元数据也是如此。未知的名称在可能时会得到拼写建议。存档字段 `engineVersion`、`commit` 和 `date` 仍
是注册的元数据；自定义注释使用 `meta.*`（例如 `meta.review=approved`）。它们保留在解析后的标题记录中，不影响时间。提示属
性保持其原有的源码顺序：后面的基线覆盖仍然替换前面的值。

`--json` 在标准输出上写出带版本的 `renderLabStoryCheck: 1` 报告，出错时以非零状态退出。诊断包括稳定的代码、严重程度、字
段和消息，已知时还有节拍/段落/片段，以及完整的可用源码范围。没有自身 IR 位置的容器报告一个显式的回退位置；缺少的列保持未
知。检查器在第一个失败处停止。重复声明还在 `related` 中包含第一个位置；标题位置指向定位的标题文本，因为 IR 没有属性的范
围。较旧的宿主编译失败可能只提供渲染好的诊断；报告此时保留该消息，并把其位置标为回退位置。

每次普通构建都在选择旁白设备或合成语音之前运行语义预检。计时之后，它在写出准备好的输出之前运行宿主完整的时间线验证，
`--prepare-only` 也是如此。时间线原有的 `source` 仍是其节拍 ID；旁边单独的、带版本的 `timeline.provenance.json` 把键映射
到它们的源码范围，不改变播放数据。不渲染地验证直接提供的时间线：

```sh
target/release/render-lab --package godot_ssr story check --timeline path/to/timeline.json
```

机器接口 `story check FILE` 接受来自 `preflight.normalized` 的 `{renderLabStory: 1, cues: [...]}`，或用 `-` 从标准输入读
取 JSON。带 `--timeline` 时，它接受原始时间线或 `{timeline: ..., provenance: [...]}`；后者为失败提供源码位置。两种形式都
不执行脚本动作或播放效果。

对故事板形式或流水线的修改不应改变视频所说或所显示的任何内容。`compare.py` 检查这一点：在修改前保存每个版本准备好的输
出，修改后重新准备，然后比较（时间线按值，字幕和文档逐字节，旁白音轨按哈希，并且没有重新合成任何片段）：

```sh
python3 tools/video/compare.py save /tmp/before        # after build.py --all --prepare-only
python3 tools/video/compare.py /tmp/before /tmp/after   # after the change, the same build, and a save to /tmp/after
```

### Lamlet 使用方的回归检查

`regression.py` 把这一比较变成公开的 SSR、SDFGI、VoxelGI 和 O3DE Lighting 故事的严格关卡，包括英文版和每个声明的译本。它
在缓存的语音和测量的词时间上运行正式的准备流水线，检查每项研究的实时脚本，并保存文档 IR 以及每个准备好的输出。缺少版本、
文件、音频或词时间都会使采集失败；不完整的采集无法通过比较。缓存的 WAV 和计时附属文件会计算哈希，因此同名下内容的改变会
被发现。每次采集都准备到一个新目录中，因此旧输出无法掩盖缺失的新产物，已有的视频和时间线构建也会保留。

构建固定版本的宿主程序及其包库，并用普通构建工具准备一次旁白缓存（`--prepare-only --tts-device cpu`，每项研究先英文版后
zh-CN）。关卡本身从不合成语音或渲染帧。即使缓存完整，它也需要 `setup.sh` 提供的视频 Python 环境和语音的音素转换器。然
后，在同一个内容检出中：

```sh
python3 tools/video/regression.py save /tmp/lamlet-before
python3 tools/video/regression.py save /tmp/lamlet-after --binary /path/to/candidate/target/release/render-lab
python3 tools/video/regression.py compare /tmp/lamlet-before /tmp/lamlet-after
```

在一个用后即弃的源码检出中构建候选版本及其**所有匹配的公开包库**。要测试 Lamlet 的本地修订，只在这个用后即弃的工作区中把
`lamlet` 和 `lamlet-doc` 都从 `https://github.com/lamlet/lamlet` 修补到该修订，离线解析其临时的锁文件，然后用
`--release --locked --offline` 构建。保持本检出的清单、锁文件和 vendor 不变。候选版本是宿主程序的构建，而不是独立的
`lamlet` 可执行文件：宿主的原生函数、转换和演示扩展都是所检查约定的一部分。

采集目录必须是新的。`--package godot_ssr`（可重复）选择较小的语料；两次采集必须选择相同的用例和语言。每次采集都有
`outputs/`、每条命令的 `logs/`，以及记录语料、产物哈希、宿主哈希和锁文件哈希的完成标记 `manifest.json`。输入哈希检测两次
采集之间内容的变化；宿主程序的变化是预期的。任何输出缺失或改变时，比较以非零状态退出。在有其构建和旁白缓存的 CI 中运行该
关卡。用以下命令测试关卡本身：

```sh
python3 -m unittest tools/video/test_markup.py tools/video/test_presentation.py tools/video/test_compare.py tools/video/test_regression.py tools/video/test_preflight.py tools/video/test_structure.py tools/video/test_lint.py
```

这一关卡证明真实文档的编译和准备是兼容的，包括脚本钩子的发现。它不执行实时钩子，也不证明它们的确定性、失败恢复、最终的
GPU 外观或渲染时间；这些需要另外的运行时和渲染测试。

## 输入

研究把它的视频放在自己的包中，即 `packages/<package>/video/`（构建工具查找 `investigation` 指向它的那个 `video.json`）：

- **`video.json`**：路径（故事板、译本、图示、源码索引、伪代码、时间线目录，以及可选的每种语言的 `build` 和
  `audioCache`）、输出名称、引擎标签、验证期望的时长、阅读路径、`pronunciations`（词如何朗读；字幕保留书写形式），以及每
  种语言的文档文本。
- **`storyboard.lam`**：以 Lamlet 演示文稿写成的章节、节拍和旁白（lamlet-present 的文档格式，用实验室固定版本的 Lamlet
  读取：`render-lab lamlet ir`、`lamlet.py`；`presentation.py` 把它转为分镜）。它的第一行导入 `std`、`content`、
  `present` 以及该研究的提示词汇表，词汇表以其包命名（`$[Import* godot_voxelgi]`；还有 `render_lab`，用于以文字读出的数
  字）。一级标题是视频，其文本是标题，其属性是标题头的其余部分：
  `# How VoxelGI Lights a Room {#video subtitle="…" fps=30 width=1920 height=1080}`。
  `## Title {#c11 number=11 target=150 summary="…" sources="a, b"}` 开始一个章节（`target` 以秒计），
  `### Headline {#beat-id kind=3d}` 开始一个节拍，其场景类型为 `3d`（实验室的 3D 画面）或 `2d`（取而代之的一页：
  `diagram=` 所指的图像，`graph=` 所指的帧图及其 `focus="A, B"` 节点，`math=` 所指的数学场景（包脚本中的 `Math` 钩子，绘
  制在画布上，lab/src/math/；它的提示像 3D 节拍那样设置数值，见 `render-lab-math` 技能），或者不带这些时其 `sources=` 的
  源码卡片），带有 `diagram`、`graph`、`math`、`focus`、`sources`、`hold`、`density` 属性（带引号的值可以包含空格，但不
  能包含引号或花括号；`density` 在 0 到 1 之间，省略时为 1，是节拍的讲解密度，写入时间线的节拍，`check.py --animations`
  依据它验证每章播放的动画，见 density.py）。故事板和时间线只接受 `3d` 和 `2d` 两种场景类型；暂停的时间线会把 2D 场景保
  留在屏幕上。在第一句之前，一段提示设置节拍的键，每个提示一个。之后每段是一个句子：其文字是 CommonMark（`$` 写作
  `$$`），带有它的提示（见下）；第一个词之前的提示在句子开始时触发。提示的属性是该研究的词汇表：
  `render-lab --package <name> story keys` 列出它们，构建工具在读取故事板之前把它们作为类型化函数写入包的
  `build/<package>.lam`，因此拼错的键是未知名称，错误的值是类型错误，都报在故事板的那一行。每个函数以其键命名
  （`camera.yaw` 是 `{cameraYaw 24.0}`），但 `code` 是 `listing`，`image` 是 `inset`，`animate` 是 `motion`，`ease` 是
  `easing`；带选项的键还为每个选项提供一个函数（`panelCode`、`demoRoom`、`imageCornerTopLeft`），`{attr "key" "value"}`
  以文本写入任意键。这些键是：镜头参数（被提示保留的名称，如 `formula`，写作 `param.formula`，即 `{paramFormula 1.0}`；
  `render-lab --package <name> values` 列出每个键，包括着色器的标记数值及其分量；一个值是数字，不论其类型都写作 Float，
  因为时间线会混合每个值，或是向量，`{lightPosition {' 0.4 1.9 0.8}}`，或是按名称给出的选项，`{viewModeNdotl}`，实验室在
  加载时间线时按该值的声明检查它）、`demo`、`camera.target`（向量）、`camera.yaw`（`pitch`、`distance`、`fov`；
  `{cameraContinuous}` 在 `demo` 切换时保留相机）、`freeCamera.on`（`{freeCameraOn 1.0}`：从自由相机看到的场景，演示仍跟
  随主相机，主相机连同其视锥一起绘制，并在角落显示它自己的视图），由 `freeCamera.target`、`freeCamera.yaw`（`pitch`、
  `distance`、`fov`；开启时 `cameraDrift` 摇动它而不是主相机，`demo` 切换会关闭它）放置，`frame.width` 和 `frame.height`
  （`{frameWidth 1100.0} {frameHeight 1080.0}`：场景以该尺寸渲染并缩放到视口中，因此依赖其像素的内容，如半尺寸 pass 或金
  字塔的单元，在任何分辨率下、在任何面板旁边都相同；默认值 0 跟随视口；在切镜时设置它，因为混合会渲染其间的每个尺寸），
  `record`（`"object:3"` 或 `"camera"`）、`highlight`（`"a,b"`）、`panel`（`declaration`、`values`、`memory`、`code`、
  `performance`：每个 pass 的 GPU 时间，在画面渲染时测量，用 `highlight` 指出要标出的 pass，`hidden`）、`code`
  （`listing`）、`callout`、带 `run.<arg>` 的 `run` 和 `stop`（包的动作，`render-lab actions`）、`play` 和 `playOver`
  （包脚本中的片段，`render-lab clips`）、带 `imageTitle`、`imageCorner`、`imageFrom` 和 `image.<param>` 的 `image`
  （`inset`），`imageGraph` 和 `imageShow`，以及 `imageHide`（图像，`render-lab images`、`render-lab graph`）、`blend`、
  `delay`（秒）、`ease`（`easing`：默认 `smooth`，还有 `linear`、`in`、`out`、`inOut` 或 `sine`），以及 `animate`
  （`motion`），即作为 Data 的运动（render_lab 的 `motion`，由 `markup.motion_of` 读成下面的时间线形式；
  `lab/src/animation.rs`），每个运动驱动其通道，直到后面的键设置它们；通道是一个镜头参数，或 `camera.x`、`camera.y`、
  `camera.z`（目标点）、`camera.yaw`、`camera.pitch`、`camera.distance`、`camera.fov`（或 `freeCamera` 的同名通道）：
  - `{"path": {"params": [...], "through": [[...], ...], "seconds": ...}}` 从通道的当前值出发，沿一条平滑曲线经过各个路
    径点，不在每个点停下（`ease` 控制整条曲线的节奏；`closed` 回到起点）；
  - `{"orbit": {"params": [x, y] or [x, y, z], "center": [...], "degrees": ..., "seconds": ...}}` 使一个点绕 `center` 旋
    转（两个通道时从第一个转向第二个，三个通道时绕 `axis`，默认 +y），从 `start` 或通道的当前值开始；
  - `{"wave": {"param": ..., "amplitude": ..., "period": ...}}` 围绕 `center`（默认为通道的值）叠加一个正弦，`phase` 以
    度计，`seconds` 和 `fade` 使它平滑地停止。

  每个运动都接受 `ease` 和 `repeat`（`once`、`loop`、`pingPong`）。运动的 `seconds` 可以是 `"sentence"` 或 `"beat"`：此
  时它一直运行到其句子（或节拍）结束，如下面的“`sentence` 和 `beat` 在何处结束”所述。`demo` 键把每个通道重置为演示的状
  态，因此会切断正在运行的运动。同一个键的两个运动不能驱动同一个通道（`story.motion.duplicate`），一个运动也不能两次指定
  同一个通道；后面的键接管通道是正常的。运动的数字必须是有限的（`story.motion`）。章节会通过额外的停顿拉伸到其 `target`
  （一旦测量了语音，构建就报告每章的长度、预算、自然长度以及超出预算的旁白，并在某章与预算相差超过 10% 时在写出时间线之
  前停止，因为视频的验证会拒绝它）；让预算保持在旁白的 1.2 倍左右。
- **`diagrams/*.toml`**：图示（格式见 `tools/video/diagrams.py`）：方框（可带若干行，可为虚线）、图像
  （`image = "<png key>"`：显示一张图片的节拍是只有一个节点的图示），以及连线（可带标签或为点线）；其文本是包文本的键，
  因此一个文件可用于每个版本。实验室用其共享的图视图（`lab/src/graph_view.rs`）绘制它们；`focus` 指出点亮的方框或行。一
  章中连续两个使用同一图示的节拍之间不淡出：图示从第一个节拍的焦点移到第二个节拍的焦点，方框滑动，新图片逐渐长出；图示的
  第一个节拍逐层构建它，每条连线沿其路径画出。
- **`graphs/frame.toml`**（在包中；节拍的 `graph=frame`）：作为 2D 场景的帧图，实验室根据其实时的渲染图绘制它（格式见
  `tools/video/frame_graph.py`）：帧中 pass（或资源）的分组，每组是一个方框，由节拍的 `focus` 指出（或指出其中的某个
  pass 或资源，使其行点亮），一组的 pass 写入另一组的 pass 所读取的内容时画出连线；虚线表示实验室的帧不运行的分组（离
  线、一次性或在 CPU 上构建）。标题是包文本的键（换行符会断开标题）。实验室在后台渲染节拍的 3D 画面，点亮的方框中放一张
  它所生成内容的图片（其最后一个 pass 的结果，或该组的 `picture = "<pass>.<resource>"`），图片放不下时，视图在点亮的方框
  上保持实验室的最小文字尺寸。实验室在加载时间线时检查它：组中的每个 pass，以及它指出的 pass、资源和图片。
- **`story.lam`**（可选）：包的故事库，即 Lamlet 包 `<package>_story`，由故事板导入：它重复使用的提示组（节拍的
  `opening` 键、光照基线、相机路径点），只绑定一次。它像故事板一样导入词汇表和 `render_lab`。
- **`storyboard.zh-CN.lam`**：译本，一份按 id 拥有相同标题的演示文稿（它自己的标题、章节标题、摘要和小标题；视频的
  `subtitle`、`locale`、以逗号分隔的 `glossary` 和 `captionWidth`；章节编号沿用英文版的），每个英文句子对应一段，带有其
  公式（`${math "…"}`，或 `${say {math "…"} "how it is said"}`）和代码名称（`${code "…"}`），没有自己的提示。它导入
  `std` 和 `content`，放置提示时（见下）还导入 `present` 和 `render_lab`。zh-CN 版本朗读它：见[中文旁白](#中文旁白)。
- **节奏**：视频标题的 `lead`（节拍第一句之前 0.4 秒的静音）、`gap`（句子之间 0.32 秒）、`tail`（最后一句之后 0.7 秒）、
  `maxExtraPause`（2.2 秒，章节预算最多把一次停顿延长多少）、`taggedWeight`（2.0，带提示的句子多分得多少）、`termFade`
  （0.4 秒）、`captionBridge`（0.6 秒，字幕在这么短的间隔中保持显示）和 `captionWidth`（每行 58 个字符；译本的标题给出
  zh-CN 版本的宽度，默认 64 个显示单位），省略时各取该默认值（`timeline.Pacing`）。

### `sentence` 和 `beat` 在何处结束

句子是节拍中的一个段落（tools/video/timeline.py `build_timeline`）。它的提示从其所在词开始的那一帧开始；`"sentence"` 运
动从那里运行到**下一句的开始**，而那并不是声音停下的地方：

| 边界 | 帧 |
|---|---|
| 句子的语音结束 | 句子开始 + 测得的语音时长 |
| `"sentence"` 运动结束（不是最后一句） | 下一句的开始：语音结束 + `gap` + 章节预算给它的额外停顿 |
| `"sentence"` 运动结束（最后一句） | 节拍的结束 |
| `"beat"` 运动结束，节拍结束 | 最后一次语音结束 + `tail` + 节拍的 `hold`（对 3D 节拍，还有它分得的章节剩余预算） |

因此改变节奏或章节的 `target` 会改变 `"sentence"` 运动运行的时长；必须与声音同时结束的运动应给出其 `seconds`。只有提示的
段落中的键（节拍的 `keys`）从节拍开始时开始，并且只认识 `"beat"`。

### 键重置什么、延续什么

键只设置它所指的内容。`demo` 键先启动演示的状态，然后应用键的其余部分（lab/src/shot/eval.rs `Timeline::state_at`）：

| 状态 | `demo` 键 | 由什么清除 |
|---|---|---|
| 参数、正在运行的运动 | 重置为演示的 | 后面的键 |
| 相机 | 重置为演示的，除非该键移动相机：此时从原来的位置混合过去 | 相机提示 |
| 面板、清单、记录、高亮 | 重置为演示的 | `panel…`、`code`、`record…`、`highlight…` |
| 自由相机、正在运行的动作 | 关闭、停止 | `freeCameraOn`、`{stop "…"}` |
| 场景尺寸 | 演示的（`frame`），否则为视口的 | `frameWidth`、`frameHeight` |
| 标注 | **延续** | `{callout ""}` |
| 图像（画中图）及其标记 | **延续** | `{inset ""}`（全部）、`imageHide`（一个） |
| 箭头和标签 | **延续** | `arrowHide`、`labelHide`（按名称） |
| 公式卡片 | **延续**；在显示它的节拍结束时关闭 | 带 `{formulaOff}` 的公式提示 |

故事的 `opening`（其 `video/story.lam`）是在此之上它自己的配方；render_lab 的 `narrationCleared` 一次清除三个可以清除的
延续项（标注、画中图、公式卡片），追加在节拍应当干净开始的地方。

### 文本驱动的镜头：句子中的提示

句子包含提示，即带有词汇表属性和 render_lab 类型化属性（`packages/render_lab/language/render_lab.lam`；由
`presentation.py` 读取）的 `present` 函数：点提示 `${cue "key" {' {opacity 1.0} {callout "source-key"}}}`，以及覆盖若干
词的范围 `${overText {' {radiusRange 0.0 2.0}} "step by step"}`（或带内容的 `over`：
`{cat {' {text "a "} {cue "key" …} …}}`，用于其中的提示和范围；`present` 的 `during` 和 `duringText` 为范围命名，但没有
东西需要它）。读取故事板时，render_lab 通过实验室的原生函数（`rl`，`lab/src/script/natives.rs`，配合
`render-lab --package <name> lamlet ir`）检查实验室知道的名称：标注的源码索引键、文本键（`imageTitle`、`imageMarkText`、
`labelText`）、发布的点，以及公式的 LaTeX，因此错误的名称在任何语音之前就在其所在行失败。包的代码可以为它的旁白提供数字
（`Investigation::script_natives`，即包 `<package>_natives`）：`${spoken {dispatches}}`。提示从所说和所显示的内容中剪
除，每个提示在它后面的词开始的那一帧生效。语音模型在生成音频的过程中给出每个音素的时长，因此词时间精确到采样
（`narration.py`；每个 wav 都有一个记录其词开始时间的 `<digest>.json`）。提示的属性在 `markup.py` 读取时变成键（测试：
`python3 -m unittest tools/video/test_markup.py tools/video/test_presentation.py`）。

| 提示属性 | 作用 |
|---|---|
| `{opacity 1.0} {callout "source-key"}` | 点提示：镜头参数、`callout`、`listing`（`code`）、`panel`、`demo`、`{highlightCode "listing" {' "tag"}}`、`{highlightPasses {' "pass"}}`、`{highlightFields "ObjectData" {' "field"}}`（`unhighlight` 清除它）、`recordCamera`、`{recordObject 3}`、`recordNone`、`easing`（`ease`）、`blend`（秒）、`term` |
| `{motion {' {cameraPath {' {' 18.0 16.0 6.2} {' 8.0 22.0 5.8}}}}}`、`{motion {' {path {' lightX lightY} {' {' 0.0 1.0}} sentence} {sway cameraYaw 6.0 24.0}}}` | 键启动的运动（`animate`，lab/src/animation.rs）：通道（词汇表自己的函数）经过路径点的 `path`、绕中心转过若干度的 `orbit`，或一个通道的 `sway`（正弦波），持续提示的 `beat`、`sentence` 或 `{seconds 4.0}`。包装函数补充其余部分：`eased easingSine`、`looping`、`pingPonging`、`closed`（路径）、`around`、`from`（环绕）、`centered`、`phased`、`lasting`、`fading`（波动）。`cameraPath` 和 `cameraTurn` 是相机在整个节拍中的偏航、俯仰和距离（或偏航和俯仰），`cameraPathOver` 和 `cameraTurnOver` 则持续一个 `Length`；它们的路径点可以具名，`{pose 18.0 16.0 6.2}` 和 `{aim 18.0 16.0}`。最常见的运动，即一个通道到一个值，是一个完整的属性：`{glide cameraYaw 24.0 sentence}` |
| `{inset "floodSeeds"} {imageCornerTopLeft} {imageTitle "demos.seeds"}`、`{inset ""}` | 画中图中的一张图像，按键指定：研究发布的图像（`render-lab images`；有它自己的标题和坐标轴），或包的 PNG 资源（`test/globe`），或导入的包所导出的资源（`render_lab.<key>`），以其自身尺寸显示。它在键的 `blend` 时间内淡入淡出；`imageCorner` 是 `top-left`、`top-right`（默认）、`bottom-left` 或 `bottom-right`；`imageTitle` 是包的文本键。实验室在加载时间线时检查该键 |
| `{inset "maps"} {imageFrom "probeMap"} {imageProbe {' 7.0 7.0 8.0}}`、`{imageHide {' "maps"}}` | GPU 图像：由故事命名的一个实例，属于包的着色器定义的某种图像种类（`lab/src/views.rs`；`render-lab images` 列出这些种类及其参数 `image.<param>`，在字段有该名称时写作 `imageParam…`）。实验室每帧把该种类的计算入口点运行到实例自己的纹理中，并实时显示它。后面同名的 `inset` 设置其参数（在 `blend` 时间内混合）、标题或角落；可以同时显示多张图像；`imageHide` 淡出其中一些，`{inset ""}` 淡出全部。实验室在加载时间线时检查种类和每个参数 |
| `{inset "lights"} {imageGraph "o3deLightCullingCS.tileData"} {imageShowCount} {attr "image.range" "0,16"}` | 帧图中某个资源在某个节点刚执行完时的样子（`lab/src/graph/`；`render-lab graph` 列出各个节点及其读写）：实验室在该节点之后立即绘制它，不论后面的节点如何覆盖它，使用 `imageShow` 指定的可视化方式（`color`、`unorm`、`normal`、`depth`、`ramp`、`signed`、`count`、`float`、`hash`；不指定时为格式的默认方式）及其参数（`exposure`、`channel`、`encoding`、`average`、`range`、`slice`、`level`、`axis`、`word`；用 `attr` 写，因为词汇表只有图像种类的参数）。实验室在加载时间线时检查节点、资源、可视化方式和每个参数 |
| `{inset "t0"} {mark 0.0 0.0 0.5 0.5} {imageMarkText "views.near"} {blend 1.0}`、`unmark` | 在句子讲解时指出所显示图像中的一个区域：`u0 v0 u1 v1` 是从图片左上角起的比例；区域以强调色勾勒，图片其余部分变暗，可附一个标签（`imageMarkText`，包的文本键；`""` 表示没有）。它在所指之处于 `blend` 时间内淡入，移到同一图像后面的 `mark`，`unmark` 使它淡出 |
| `{arrow "toWall"} {arrowFrom {at -2.2 0.3 -2.2}} {arrowTo {point "field.seed"}} {arrowColor "#50d7ff"} {arrowWidth 3.0}`、`{label "hot"} {labelAt {at 0.0 1.0 0.0}} {labelText "demos.key"}`、`{arrows "probe.rays"}` | 故事声明的箭头和标签（`packages/render_lab/src/annotations.rs`），绘制在画面之上：点是 `{at x y z}`（后面的键移动它时在 `blend` 时间内混合）或 `{point "key"}`，即包发布的点（`render-lab images` 列出它们），因此箭头可以跟随包所计算的内容；`arrows` 显示包发布的一组箭头。后面同名的 `arrow`/`label` 改变它；它们在 `blend` 时间内淡变；`{arrowHide {' "a"}}`、`{labelHide {' "l"}}` 隐藏其中一些，`{arrow ""}` 和 `{label ""}` 隐藏全部。实验室在加载时间线时检查每个点、箭头组、颜色和文本键 |
| `{inset "map"} {imageClick "pickCell"}` | 在查看器中时间线暂停时点击图像的图片，会以点击的位置运行包的点击处理函数（脚本中的，或 `lab/src/actions.rs` 中的 `#[click]`；`render-lab actions` 列出它们）。实验室在加载时间线时检查该处理函数 |
| `${code "LightCullingTilePrepare"}`、`${say {code "r.Example.MaxIntensity"} "max ray intensity"}` | 代码名称（不是提示）：字幕（以及任何屏幕文字）以等宽字体把它画在柔和的标签底上，语音按书写形式朗读它（或按 `say` 给出的读法），文档和字幕显示其文本。译本带有相同的名称。旁白提到的每个函数、结构体、文件和控制台变量都要这样包起来 |
| `{run "jumpFlood"} {runSeconds 0.5}`、`{stop "jumpFlood"}` | 包的动作（脚本中的，或 `lab/src/actions.rs` 中的 `#[action]`；`render-lab actions` 列出它们）：`run` 以其参数（`run.<arg>`；后面再次 `run` 它会重新启动）启动它，`stop` 停止它，`demo` 切换会停止所有动作。运行期间，它在每个键之后根据自启动以来的秒数设置镜头的数值；实验室在加载时间线时检查其名称和参数 |
| `playCombineWeights`、`${overText {' playOverCombineWeights} "words"}` | 包脚本中的片段（runtime.lam 的 `Clip`，`lab/src/clip.rs`；`render-lab clips` 列出它们）：`play` 在提示所在的词处以其自身的速度启动它，`playOver`（只用于范围）把它拉伸到与范围中的词同时结束。它的每条轨道从提示开始驱动其通道（某个数值的、相机的，或包的进度 `progress.<name>`），直到后面的键或片段接管；`demo` 切换会清除各个进度。实验室在加载时间线时检查片段的名称，在加载脚本时检查其轨道 |
| `${overText {' {radiusRange 0.0 2.0}} "…"}`、`${overCallout {' {radiusRange 0.0 2.0}} "source-key" "…"}` | 一个句子内部的范围（`overCallout`：其词以一个标注开始）：`xRange a b` 在范围开始处跳到 `a`，并恰好在范围结束处混合到 `b`（普通的值则从当前值混合） |
| `${formulaSaid "\\frac{1}{1+\\lit{1}{n}}" "one over one plus n" {'}}` | 公式：提示在视口中打开显示它的公式卡片（卡片随节拍结束或在 `{formulaOff}` 时关闭）；字幕排版显示 `say` 所显示的内容，语音朗读它的文字。`{display true}` 在卡片上以行间样式排版，`{colors "#rrggbb,…"}` 为它的 `\lit{n}{…}` 项着色，`{card false}` 只在字幕中显示（这些都放在最后一个参数的列表中）；在 String 中，LaTeX 的反斜杠要写两遍。它等同于 `${cue "formula" {' {formula "…"} …}}${say {math "…"} "…"}`，只是 LaTeX 只写一次 |
| `{term 1}` | 点亮卡片的第 `n` 项（在 `blend` 时间内淡入，默认 0.4 秒；`{term 0}` 取消点亮） |

字幕被切成单行的字幕条（视频把每条作为字幕显示在画面底部，上方有一个注明章节和节拍的小标签，左下角旁边是作为水印的引擎署
名），在词的边界处切分，从不在公式内部切分，每条从它的第一个词开始显示；`.srt` 和 `.vtt` 文件以及文稿把公式写作
`$LaTeX$`。译本的句子带有相同的公式（相同的 LaTeX，出现相同的次数），没有自己的提示。构建用
`render-lab formulas --check` 排版时间线中的每个公式（字形至少 24 px，行间公式最宽 546 px）。

实验室自己绘制公式（lab/src/formula.rs：MiTeX 把 LaTeX 转换为 Typst 数学公式，由 Typst 排版），包括字幕和公式卡片中的公
式，以及其文本表中的公式，后者写作 Fluent 函数调用 `{ FORMULA("…", display: "yes", colors: "…") }`，就像 O3DE 的读数公式
那样；代码名称写作 `{ CODE("…") }`。

## 中文旁白

zh-CN 版本在英文版本的镜头之上朗读它的译本（`speech_zh.py`）：每个句子由 Qwen3-TTS（0.6B Base 模型，每次六句）以同一位旁
白者的声音朗读，每句都从同一段参考音频克隆（`voices/zh-CN-narrator.wav` 及其转写文本；其 `.json` 记录了它如何用
Qwen3-TTS VoiceDesign 设计而成，是一个严肃、成熟的女声：内置的声音在句与句之间音高漂移），由 Qwen3-ASR 回听（听出超过四
分之一字符错误的句子会换一个种子重新朗读，最多三次，保留听得最准的那一次），并由 Qwen3-ForcedAligner 逐单位计时：单位是
一个汉字，或一串字母和数字（`zh.units`，按对齐器的方式切分）。这些模型在它们自己的进程（`zh_voice.py`）中运行，使用
`setup.sh --zh` 创建的环境，每次处理一批句子，写入共享的旁白缓存（`<digest>.wav` 和 `<digest>.json`：各单位的时间、转写
文本、其错误率，以及朗读所依据的参考 `voice`：依据另一段音频或转写文本朗读的片段会重新朗读）。仍被听出超过十分之一字符错
误的句子会列在构建的 `narration-review.md` 中，供人试听；修改文本，或修改中文语音应如何读某个词来修正它：所有包共有的误
读（厘米读成离米）放在 `tools/video/pronunciations-zh.json`，包自己的放在其 video.json 的 `pronunciationsZh` 中（对同一
个词它优先）。

英文句子的每个提示在它之前的中文单位上触发（`zh.cue_marks`）：

- 译本**锚定**它的地方：在词前放 render_lab 的 `${cueAt n}`，在范围所覆盖的词上放 `${overTextAt n "…"}`（或
  `${overAt n CONTENT}`），`n` 按顺序计数英文句子的点提示、范围和 `formulaOff`
  （`translation: the English cue 2 is a range` 及类似错误会拒绝错误的锚定）；
- 公式的卡片在译本说出该公式的地方（`${say {math "…"} "…"}`）；只显示而不说出的公式（由周围的词说出它）像其他提示一样按
  下面的规则落位；
- 其他任何提示，在中文单位中落在与它在英文词中相同的比例位置（开头的提示留在开头，覆盖整句的范围仍覆盖整句）。

设置同一事物的两个提示必须保持其英文顺序（`story.translation.order`），这样镜头的结束方式与英文版相同：同一个数值、相
机、运动所移动的通道（相机运动与相机提示，波动与其数值的提示），或演示切换所重置的内容（其数值、相机、运动、面板、清单、
记录、高亮、动作和片段；标注、画中图、箭头或标签可以越过它）；锚点落在一串字母内部时会被拒绝（`a cue cuts the word`）。

中文说同样的内容需要自己的时间（SSR 的译本是英文语音的 1.22 倍）：该版本的**语速比**是其全部语音的秒数除以英文版本的秒数
（从缓存中的英文片段读取，因此要先构建英文版本），它的章节预算和期望长度（`durationMinutes`）是英文版的数值按此比例缩放
的结果（`speech_zh.fit_budgets`，写入构建的 `budgets.json`）。译本相对其余部分过长的章节仍会在 10% 检查中失败：缩短它的
句子。

## 输出

所有内容都放进该包的旁白包 `packages/<package>_narration/`，它的演示（`for` 该包）播放时间线和旁白：

- 它的 `build/timelines/<lang>/`：`timeline.json` 和图示帧，主页的观看和 `render-lab render` 播放它们。它们是生成的，因
  此 git 忽略它们：在新的检出中，不带 `--video` 的构建会生成它们（在此之前主页显示“尚未构建”）。
- 它的 `build/video/<lang>/`：视频（带 `--video` 时）、`narration.wav`、字幕、`chapters.txt`（每章一行 `MM:SS Title`，用
  于视频网站的简介）、`script.md`、`source-reading-guide.md`、`preview.html`、`NOTICE.txt`（包的 `[[notice]]` 以及每项的
  许可证文本）、`contact-sheet.png`、`poster.png`、`snapshots/`、日志，以及 `verification-report.{json,md}`（被 git 忽
  略）。带有声明的包会在最后一章末尾得到一张结尾的声明卡片（一个无声的 2D 节拍，时长为 `timeline.py` 的 `NOTICES` 秒），
  不计入该章的预算。旁白缓存由各个版本共享，位于 `audio/`。zh-CN 版本的 `narration-review.md` 列出需要试听的句子（见
  上）。

## 环境

`setup.sh` 在 `.cache/video-env` 中创建一个 Conda 前缀（Python 3.11、FFmpeg），安装 Piper 1.3.0 和 ONNX（用于语音的音素
时长），并把 `en_US-lessac-medium` 语音下载到 `.cache/video-voices`；`--gpu` 在 `.cache/video-tts-gpu` 中加入 CUDA 版的
ONNX Runtime 和 cuDNN（CUDA 13 运行时来自系统）。要重用已有的安装，把 `RENDER_LAB_VIDEO_ENV`、`RENDER_LAB_VOICES` 和
`RENDER_LAB_TTS_GPU` 指向它。`build.py` 会在该环境的 Python 下重新运行自己。

`--zh` 加入中文语音：`.cache/video-tts-zh` 中它自己的 Conda 前缀（Python 3.12；带 CUDA 的 PyTorch 2.11、`qwen-tts` 和
`qwen-asr`，来自 `requirements-zh.txt` 和 `requirements-zh-asr.txt`），以及 `speech_zh.py` 指定修订版本的三个模型（约
9 GB，位于 `.cache/huggingface`，只从那里读取）。新的参考音频会重新朗读每个中文句子（它的哈希是每个片段名称的一部分）。
它们在 6 GB 的 GPU 上逐个运行（语音模型同时朗读六句时最多占约 4.7 GB，速度约为朗读时长的 4.8 倍：0.6B 比 1.7B 的音高更稳
定、错误更少，而且运行更快）；`--tts-device cpu` 在 CPU 上运行它们，慢得多。`RENDER_LAB_TTS_ZH` 和
`RENDER_LAB_TTS_MODELS` 指向已有的安装。中文句子全部在缓存中的构建（`--cached-audio-only`）不需要中文语音。

## 验证

构建检查文件（30 fps 的 H.264，来自任一编码器，分辨率为构建的 `--resolution`，默认 1080p；BT.709，AAC）、其时长与时间线
及期望范围的比较、帧数、每章与预算的偏差在 10% 以内、完整解码、音频电平、字幕行长、渲染报告（文字至少 24 px，标签在视口
之内且互不重叠）、图示标签、引擎检出的提交、文档中的每个相对链接、`render-lab selftest --timeline`（每个场景节拍都可读
取），以及 Rust 和 WGSL 的布局。zh-CN 构建还检查其旁白是它自己的，它具有英文版本的章节、节拍和镜头（每个键都相同，只是落
下的时间不同），并且它不改变英文版本。
