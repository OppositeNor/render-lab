# 使用 Render Lab

[Render Lab](../README.zh-CN.md) · [构建](../BUILD.zh-CN.md) · [English](usage.md)

## 主页与设置

不带命令启动时，`render-lab` 先在标题画面背后的场景加载时显示加载页面，然后打开一个类似游戏的**标题画面**，位于磨砂玻璃之后，有**开始**、**设置**、**包**（每个已安装的包、它的状态以及它缺少什么）和**退出**四个按钮，
右上角是地球图标和当前语言（点击后打开设置页面的语言选项），左下角显示版权、许可证和版本。启动时先以设置的语言显示光敏性癫痫警告，点击**继续**后关闭；
保存的设置改变语言时，会再以新语言显示一次。

- **包**页面左侧列出所有包，被拒绝和等待中的包排在前面。显示名称下方的灰色 ID 可用于 `--package`。
  绿点表示已启用，橙点表示已启用但有可选包或工具运行环境不可用，红点表示等待中或已拒绝。
  选中一个包后，右侧会显示状态、作者和许可证，以及可用的简介、缺少的依赖和可下载的旁白。
  如果无法读取清单，右侧会显示用作 ID 的目录名、拒绝状态和错误信息。
- **开始**打开选择页面：已安装研究中的引擎与功能。每个功能都可以观看讲解视频、探索演示、做实验；它的包带有测验时，还可以**参加测验**：关于它的故事的选择题，每道题显示在它所问的演示的实时画面右边，可以转动、点击并调整这个画面来找到答案，最后给出得分。
- **设置**编辑 `~/.config/render-lab/config.toml` 中的设置：设置了绝对的 `$XDG_CONFIG_HOME` 时改用 `$XDG_CONFIG_HOME/render-lab/config.toml`（相对路径会被忽略）；Windows 上则以 `%APPDATA%\render-lab\config.toml` 作为后备。每个类别一个标签页：
  - **界面**：**语言**（English 或中文：主页的文字，以及选择页面首先提供的旁白视频版本，某个特性没有这种语言的版本时使用英文版；演示也使用该语言）
    和**主题**，即主页和查看器的配色（见下）。
  - **渲染**：**全屏**。
  - **声音**：**音乐**和**旁白**的音量，每个音量都是一个滑块加一个静音按钮（静音时保留音量）。查看器的时间轴也可以设置旁白的音量；
    查看器关闭时会把它写入文件。

  **保存并应用**会立即应用界面和声音设置并写入文件。渲染设置的更改则先在十秒倒计时内试用：**应用**保留它并写入文件，而**恢复**、Esc
  或等待倒计时结束都会还原之前的设置。点击保存并应用之前不会写入任何内容。没有需要保存的内容时，第一个按钮是**返回**；有修改的标签页带一个圆点，
  与默认值不同的选项会被标记，并带有只恢复该项的**恢复**按钮；**放弃**丢弃修改，**恢复默认**显示默认值。
- **主题**是 TOML 文件，每个主题一个，以文件名（不含扩展名）命名（设置中写作 `theme = "tokyo-night"`）。实验室在运行时从程序旁边的
  `themes/` 读取它们，构建会把自带的主题（来自 [`themes/`](../themes)：**One Dark Pro**、**Tokyo Night** 和 **VS Code**）放在那里；
  也从设置文件夹的 `themes/`（`~/.config/render-lab/themes/`；Windows 上是 `%APPDATA%\render-lab\themes\`）读取，其中的文件取代程序旁边的同名文件。该文件夹遵循设置文件的优先级：设置了绝对的 `$XDG_CONFIG_HOME` 时改用 `$XDG_CONFIG_HOME/render-lab/themes/`，否则 Windows 上回退到 `%APPDATA%\render-lab\themes`。主题给出自己的名称并设置界面的每一种颜色；
  [`themes/one-dark-pro.toml`](../themes/one-dark-pro.toml) 说明了每个键。实验室自己的配色是内置主题 **Render Lab**，它是默认主题，录制始终使用它，
  因此录制的画面从不依赖设置。
- **每个滑块、复选框和选项**的名称后都有一个 **?**：把指针移到上面，会用界面语言说明这个数值的作用。
- **查看器的窗口**：顶栏放作用于查看器的控件（各个演示、播放、单步、重置、时间轴、**窗口**菜单、主页），底栏放时间轴；其余内容都在窗口里，
  每个窗口的标题栏都相同。**控制**窗口有各个标签页（滑块、实验、代码、源码……），末尾是 **重置参数** 和 **自由相机**，下面是当前标签页的数值；
  **数据**窗口（面板）显示这一帧的数据记录、读数、代码列表或图；**场景**窗口列出场景中的内容（见下）。窗口可以停靠在左侧、右侧或底部，
  视口占据其余部分；也可以浮在视口上方：拖动标题栏移动窗口，拖到某条边缘附近松开即可停靠在那里（松开前该边缘会先亮起）；拖动停靠窗口的内侧边缘
  或浮动窗口的右下角可以调整大小；标题栏上的箭头把窗口折叠为标题栏，双击标题栏让窗口回到原位。**窗口**菜单显示或隐藏每个窗口，
  其中的 **重置布局** 把所有窗口恢复原位，设置页的 **恢复默认** 也会恢复。每次调整结束时，窗口的位置会写入设置文件，下次打开查看器时会恢复。
  录制始终使用固定布局。
- **视口中的相机**：拖动环绕，按住 **Shift** 拖动（或用中键）平移，滚轮缩放。按住 **右键** 可以飞行：指针绕视点转动视角，**W A S D**
  沿视线方向移动，**Q** 和 **E** 沿世界的竖直方向下降和上升，按住 **Shift** 更快，飞行时滚轮设置速度。
- **场景窗口**列出场景中的对象，以及演示放置的光源和点。选中一项后，视口中会出现它的操纵器，列表下方显示它的数值：**移动** 沿箭头或在方块所在平面内拖动它，
  **旋转** 用圆环绕竖直方向转动它，**缩放** 用手柄调整大小；滑块精确设置同样的数值（时间轴和故事也可以设置：`object.teapot.x`、`object.teapot.yaw` 等）。
  **聚焦**（**F** 键）把相机转向它；**复位** 让它回到原位。用从场景烘焙的数据绘制场景的研究会让对象保持固定，墙和地板也总是保持原位。
- **F11** 把窗口（主页或查看器）的截图保存到 `build/screenshots/`。

## 命令

在仓库根目录运行：

```bash
cargo run --release                                   # 主页
cargo run --release -- --list                         # 含有研究的包（--package 可用的取值）
cargo run --release -- home --snapshot home.png       # 离屏渲染标题画面（--page select、config、packages、title-card、starting、viewer、viewer-timeline、viewer-experiments、viewer-compare 或 viewer-quiz 渲染其他页面）
cargo run --release -- home --autotest home.json      # 离屏点击测试主页（使用自己的设置文件）
```

实验室还有 `render`（把时间线录制到 FFmpeg）、`selftest`、`layout` 和 `viewer-autotest`，每个命令都接受
`--package PACKAGE`（默认：列表中的第一项）：

```bash
cargo run --release -- --package o3de_lighting selftest --report o3de.json   # 移植代码对照其 CPU 镜像、画面与源码引用
```

`graph --json` 打印帧图，`pass-source <node>` 以文本打印 pass 的 WGSL，`performance --json [--demo <key>]` 在离屏会话中测量每个 pass 的 GPU 耗时。

## MCP

可选的 [MCP 包](../packages/mcp/manifest.toml)使用系统中的 Python 3（至少 3.10）及其标准库。
运行 `render-lab tools` 检查可用性。打开**包 → Render Lab MCP → 配置 MCP**，
点击**复制提示词**，然后粘贴给与 Render Lab 在同一台机器上的智能体。
提示词请智能体安装服务器，并附上可执行文件路径和启动参数。智能体自行选择适合其客户端的配置方式。

在 Linux 上，复制按钮使用 `wl-copy`、`xclip` 或 `xsel`。复制失败时仍可查看预览。
预览使用当前可执行文件的绝对路径。若移动文件，请更新客户端配置。手动配置时可参考以下示例。

```json
{"command": "/absolute/path/to/render-lab", "args": ["tool", "mcp.mcp"]}
```

第一个 `mcp` 是包 ID，第二个是工具键。使用 Claude Code 时，在终端中用可执行文件的绝对路径注册。

```sh
claude mcp add render-lab -- /absolute/path/to/render-lab tool mcp.mcp
```

在源码目录中也可运行 `python3 packages/mcp/tools/mcp.py --root /path/to/render-lab`。
脚本读取 `--root` 或 `RENDER_LAB_ROOT`，默认使用该目录下的发布版。可用 `RENDER_LAB_BIN`
指定其他版本。包启动器会设置这两个变量。服务器不会自行构建实验室。`status` 返回根目录、
可执行文件、修改时间（Unix 秒）和 RPC 进程状态。重新构建后，当前任务结束后的下一次调用
会启动新会话，需要重新打开演示。

- 用 `list_investigations` 或 `packages` 查看已安装的包。一个包有多项研究时使用 `包名:引擎/功能`。
- 调用 `session_open`，传入 `package` 和可选的 `demo`，再调用 `session_values_set`、
  `session_step` 和 `session_read` 获取 PNG。可用的 RPC 方法都带有 `session_` 前缀，
  方法名中的点换成下划线。收到回复后再关闭标准输入。要撤回排队的调用，请发送带有 `requestId` 的 `notifications/cancelled`。
  关闭标准输入时，服务器会放弃排队的调用、中断 `session_wait`，并请求取消正在运行的作业。已经开始的绘制会持有 GPU 锁直到结束。
- [独立查询](mcp/queries.zh-CN.md)、脚本工具和 `snapshot` 分别运行独立命令，超时为 120 秒。
  `query_resources` 和 `query_series` 不需要指定包，其他查询需要 `package`。
  例如，`query_values` 还可按 `label` 和 `scope` 筛选。
  `snapshot` 可选 `package`、`width` 和 `height`（64–8192 像素），
  需要传入本地页面 `page`，如 `viewer:room`
  或 `viewer-graph`。服务器退出时会删除临时 PNG 和实验结果。自检报告保存在 `build/rpc`。
- [检查工具](mcp/checks.zh-CN.md)返回结构化报告。只有 `selftest` 需要 GPU。
- `experiment_plan(package, experiment)` 列出实验将运行的各项（与 `experiment --dry-run --json` 相同）。
  `experiment_run` 将实验作为作业运行到服务器的目录；在 MCP 2025-11-25 下传 `task: {}` 可获取进度并用
  `tasks/cancel` 取消。`experiment_report(dir)` 运行 `tools/experiments/report.py`，先返回表格 JSON，
  再返回生成的图表和图像网格 PNG。`experiment_plan` 和 `experiment_run` 接受文件路径、包资源键或内联 TOML。详见[实验](mcp/experiments.zh-CN.md)。
- [讲解稿审阅工具](mcp/story.zh-CN.md)可解释节拍、检查动画密度和旁白、比较准备好的输出并预览静帧。
- `session_experiment` 和 `session_selftest` 返回作业号，可作为 `id` 传给 `session_job_status`
  和 `session_job_cancel`。RPC 进程重启后，旧作业号失效。使用 MCP 2025-11-25 时，可在 `tools/call` 参数中加入 `task: {}`，
  用返回的任务 ID 调用 `tasks/get`、`tasks/result` 和 `tasks/cancel`。用 `tasks/list` 查看任务。提供 `_meta.progressToken` 可接收进度通知。
- GPU 调用等待前一项作业结束，取消时也一样。适配器、视频构建脚本和同一源码目录中的发布版构建
  共用 Cargo 的 `target/release/.cargo-lock`。若其他进程持续占锁一秒，GPU 调用会返回 `GPU busy`。若使用其他构建目录，需另行协调。

各项功能见[工具指南](mcp/)，模块接口见[添加 MCP 功能](adding-an-mcp-feature.zh-CN.md)。

### 包中的 Python 工具

可信的包可将脚本放在 `tools/example.py`，并在清单中添加以下声明。

```toml
[[provides]]
type = "tool"
key = "example"
runtime = "python3"
```

要提供客户端配置选项，请为每个选项声明一个 `type = "integration"` 的 `[[provides]]`，
指定唯一的 `key`、本地化标题 `title-text` 和同一包中的工具键 `tool`。
`command` 数组给出带引号的程序路径和工具参数之前的命令词。
`json-path` 数组给出启动条目的外层键，`[]` 表示直接输出启动条目。每个选项选用一种格式。
用 `prompt-text` 指定 Fluent 文本键，即可在生成的内容前加上说明。
[MCP 包](../packages/mcp/manifest.toml)配合 `json-path = []` 将可执行文件和参数列表作为数据交给智能体。

实验室使用显式根目录（`--root` 或 `RENDER_LAB_ROOT`）运行时，生成的启动命令会以绝对路径 `--root` 传入该目录。
设置了 `RENDER_LAB_PACKAGES` 覆盖时，JSON 条目会把它放进 `env` 对象；命令格式的预览无法携带环境变量，因此会
附上需要设置的变量及其值。

实验室将脚本与清单一起打包。只有显式运行 `render-lab tool example -- ARG` 才会启动脚本。
脚本使用当前用户的权限，继承标准流和工作目录。实验室设置 `RENDER_LAB_BIN`、`RENDER_LAB_ROOT`、
`RENDER_LAB_PACKAGE_DIR` 和 `RENDER_LAB_VERSION`。Python 在隔离模式下运行，请将工具写成单个文件。
实验室不会安装依赖。

实验室按需检查一次 PATH 中的 `python3` 和 `python`（Windows 上依次检查 `py -3`、`python` 和 `python3`）。
也可在客户端环境中将 `RENDER_LAB_PYTHON` 设为解释器的绝对路径并重启，此时不再搜索 PATH。
灰点表示正在检查 Python。解释器不可用时，包仍处于激活状态，包页面会显示橙色圆点并说明原因。`tools --json`、
`packages --json` 和 RPC 包信息的 `tools` 字段通过 `available` 和 `reason` 报告工具状态。
检查只涵盖解释器。其他依赖错误由脚本在运行时写入标准错误流。

## 从其他程序驱动（`render-lab rpc`）

`render-lab rpc` 在 stdin/stdout 上使用按行分隔的 JSON-RPC 2.0，并在调用之间保持一个离屏查看器：一次 `open` 演示，随后设置值
与相机、步进帧、读取图像与被检查的资源、查询帧图与 GPU 耗时、重载编辑过的内容，并把实验与自检作为作业运行。日志写到 stderr；
`describe` 列出每个方法及其参数与结果的 JSON Schema。接口是通用的：包名、调查名、演示名与值名都作为字符串传入，运行时再查找。
```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"describe"}' | cargo run --release -- rpc
```
`packages` 和 `packages --json` 现在用 `id` 返回包 ID（旧版使用 `name`），用 `name` 返回显示名称。调用 `open` 或使用 `--package` 时传入 ID，例如 **Godot SSR** 的 `godot_ssr`。

方法有 `describe`、`investigations`、`packages`、`open`、`step`、`read`、`values.list`、`values.set`、`camera.get`、
`camera.set`、`graph`、`perf`、`reload`、`experiment`、`selftest`、`job.status`、`job.cancel`；`job.progress` 与
`job.finished` 通知报告长任务。`read` 返回 base64 PNG 或原始 RGBA（整帧 `frame`、视口 `viewport`、命名视图
`view:<name>`、或某节点之后的 `<node>.<resource>`），`maxSide` 可缩小。`open` 像快照页一样稳定场景，因此 `open` 之后的
`read` 就是 `home --snapshot --page viewer:<demo>` 用会话的固定设置（英文、默认布局）画出的帧；自定义设置文件下的快照会按该文件的语言与布局绘制。`rect` 是源帧像素坐标，`frame` 是会话已画的帧数（`open` 稳定后为 16），读取检查器图像会前进两帧；`viewer:<demo>?<key>=<value>` 页会按停靠面板的同一路径设值。
`reload` 重新 cook 并重读**着色器、文本、脚本与场景**；损坏的编辑会被报告，最后一次有效内容继续运行。包清单、包代码、
`params.toml`/`demos/`、WGSL 标记值与结构布局、`shading.toml` 以及环境/茶壶/地形解码仍需重启。`experiment` 与 `selftest`
在子进程中运行，立刻返回作业 id；结果写到 `build/rpc/`（除非指定目录），同一时间只运行一个 GPU 作业；`job.cancel` 结束任务及其启动的进程（Unix 上为子进程组，Windows 上为其作业对象）；其回答的 `state` 仍为 `running` 并带 `cancelling`，直到 `job.finished` 报告 `cancelled`。
检查：`python3 tools/rpc_check.py --all`（需要 GPU）；`python3 -m unittest tools/test_rpc_check.py` 无需 GPU，检查其文件名与文本编码。
`python3 tools/rpc_properties.py --all`（需要 GPU）检查任何输入下都应成立的性质，覆盖每个调查（`--package` 可缩小范围）：每个值拒绝错误类型与超出范围的数，并能在范围两端绘制；被拒绝的调用不改变任何东西；一个演示打开两次、绘制两次结果相同，切换到其他演示后回来也相同；帧图列出的每个资源都能在检查器中读取；每个方法拒绝其 `describe` 模式所拒绝的参数。CI 在软件 Vulkan 上对一个调查运行这两项检查。

## 旁白视频

研究的旁白视频由 [`tools/video`](../tools/video/README.zh-CN.md) 根据其分镜脚本构建：

```bash
bash tools/video/setup.sh --gpu                                     # 只需一次：在 .cache/ 下安装 Piper 和 FFmpeg
python3 tools/video/build.py --package o3de_lighting          # 查看器播放的旁白与时间线
python3 tools/video/build.py --package o3de_lighting --lang zh-CN
python3 tools/video/build.py --package o3de_lighting --video  # 另外生成 packages/o3de_lighting_narration/build/video/en/o3de-lighting.mp4
```
