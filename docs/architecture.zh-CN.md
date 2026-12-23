# 架构与代码导览

[Render Lab](../README.zh-CN.md) · [构建](../BUILD.zh-CN.md) · [English](architecture.md)

## 应用与界面

| 路径 | 作用 |
|---|---|
| [`src/main.rs`](../src/main.rs)、[`lab/`](../lab/Cargo.toml)、[`lab/src/cli.rs`](../lab/src/cli.rs) | 二进制程序，只负责运行实验室：实验室是一个 Rust dylib，二进制程序和每个包的库都链接它，因此共享同一个实验室（它的代码和状态）。命令行属于实验室。 |
| [`lab/src/home/`](../lab/src/home/)、[`lab/src/frost.rs`](../lab/src/frost.rs)、[`packages/render_lab/shaders/frost.wgsl`](../packages/render_lab/shaders/frost.wgsl) | 主页用自己的 `HomeModel` 保存当前页面、设置和选择。标题、设置、包和选择页面共用 `investigations::title` 提供的背景场景。场景经过降采样后，磨砂效果着色器将它模糊、着色并加上颗粒。 |
| [`lab/src/config.rs`](../lab/src/config.rs)、[`lab/src/volume.rs`](../lab/src/volume.rs) | 设置文件：它的位置、读取（使用 `toml_edit`）和写入；声音的音量（音量值和静音开关）及其滑块，用于设置页面和查看器的面板。 |
| [`lab/src/theme.rs`](../lab/src/theme.rs)、[`lab/src/palette.rs`](../lab/src/palette.rs)、[`themes/`](../themes) | 主题：查找并读取主题文件（构建会把 `themes/` 复制到程序旁边），以及正在使用的界面颜色（`palette::theme()`、`palette::text()` 等），设置主题之前是实验室自己的配色；叠加图形的颜色保持不变。 |
| [`lab/src/loading.rs`](../lab/src/loading.rs) | 主页需要背景或查看器打开场景时，工作线程准备资源、`Statics` 和渲染器，窗口同时显示进度。用 `home --snapshot` 配合 `--page starting` 或 `--page loading` 可分别离屏预览主页和查看器的加载画面。 |
| [`lab/src/viewer/`](../lab/src/viewer/) | 查看器的运行时、模型、控制器和视图，包括交互式停靠面板和离屏画面。 |
| [`lab/src/rpc/`](../lab/src/rpc/) | JSON-RPC 方法、模式和错误。请求由标准输入或本地端点传入，经过分发后交给运行时。 |
| [`lab/src/remote/`](../lab/src/remote/) | 为桌面实验室和 `rpc --listen` 提供本地端点发现、同一用户的客户端连接和消息传输。 |

## 模型、控制器与视图

主页和查看器独立运行。主页上的操作向 [`home_update`](../lab/src/home/model.rs) 发送 `HomeMsg`。
[主页运行时](../lab/src/home/runtime.rs) 执行返回的副作用，并把导航选择交给打开查看器的代码。

在查看器中，控制器发送的 [`Msg`](../lab/src/viewer/msg.rs) 包含变更 `Change` 和来源 `Source`。
同一次拖动的各步还带有相同的 `GestureId`。只有 [`update`](../lab/src/viewer/model/update.rs) 能在检查变更后
修改 [`Model`](../lab/src/viewer/model.rs)。如果拒绝变更，它会返回 `Refusal`，[RPC 后端](../lab/src/rpc/backend.rs)
将其转换为协议错误。

[运行时](../lab/src/viewer/runtime.rs) 持有当前的 `Viewer`，按顺序执行变更获准后产生的[副作用](../lab/src/viewer/effect.rs)。
例如，开始播放时可以启动音频并设置时钟的基准时间。视图读取更新后的模型。下一次指针事件会用到窗口刚绘制的布局。

| [控制器](../lab/src/viewer/control/) | 输入与响应 |
|---|---|
| `input.rs` | 跟踪按键和指针手势，发送相机、操纵器和选择的变更。 |
| `rpc.rs` | 跟踪智能体、调用和等待帧的请求。智能体的编辑和动画的每一步分别标记不同的来源。 |
| `clock.rs` | 根据经过的时间推进时间线和演示。 |
| `script.rs` | 驱动快照和测试。`ViewerTest::tick` 读取 `&Model`，返回 `Vec<Change>`。运行时将这些变更的来源标为 `Source::Script`。 |
| `watcher.rs` | 检测着色器文件的变动，运行时由此重新加载管线，模型保持不变。 |

[窗口视图](../lab/src/viewer/view/window.rs) 把画面呈现到窗口表面，[离屏视图](../lab/src/viewer/view/offscreen.rs)
提供可回读的像素。两者共用查看器运行时。桌面播放跟随时钟，逐帧推进的 RPC 会话则在两次请求之间保留画面。
[查询](../lab/src/viewer/view/query.rs) 读取查看器状态和帧数据。检查器使用独立的渲染目标，因此读取时能保留当前显示的画面。

## 场景与渲染

| 路径 | 作用 |
|---|---|
| [`lab/src/text.rs`](../lab/src/text.rs)、[`lab/src/readback.rs`](../lab/src/readback.rs)、[`lab/src/gpu.rs`](../lab/src/gpu.rs) | 字体与文字、回读画面并保存为 PNG，以及 GPU 设备。文本表、伪代码清单和源码索引都是各层包中的资源，首次使用时读取（`i18n::Table`）。 |
| [`lab/src/formula.rs`](../lab/src/formula.rs)、[`lab/src/rich_text.rs`](../lab/src/rich_text.rs)、[`packages/render_lab/assets/mitex/`](../packages/render_lab/assets/mitex) | 公式：LaTeX 由 Typst（通过 MiTeX 的 scope）排版为绘制时着色的覆盖遮罩，以及把带公式标签的文字排在同一条基线上。 |
| [`lab/src/scene.rs`](../lab/src/scene.rs)、[`packages/render_lab/scenes/`](../packages/render_lab/scenes/study-room.lam)、[`lab/src/terrain.rs`](../lab/src/terrain.rs) | 实验室的场景，按 `SceneId` 区分：书房，以及天空下的丘陵地形。每个场景是一个数据文件，即资源 `scene/<key>`（其物体、形状、材质、光源、光照常数、相机从何处观看，以及地形的高度场），在首次构建场景时读取。每个演示显示其中一个（`Investigation::demo_scene`，默认为书房）；渲染器在某帧首次需要时准备场景，并保留它以便切换回来；当一项研究的演示使用多个场景时，查看器为每个场景显示一个标签页，旁边是该场景的演示。地形是网格上的高度场（`SHAPE_TERRAIN`），绘制为三角形，并在 GPU（`intersectTerrain`）和 CPU（`Terrain::intersect`）上逐格追踪；其高度来自给定的采样，或者（可选）固定种子的分形 Perlin 噪声。 |
| `lab/src/*.rs`（其余文件） | 场景渲染器、确定性录制器、时间线播放器及其动画（`animation.rs`：缓动、路径、环绕、波动和 Play 片段）、故事在包代码中运行的动作（`actions.rs`，用 `#[lab::actions]` 声明）、包的着色器定义、由故事创建实例的 GPU 图像种类（`views.rs`；种类可用 `reads=` 读取包的 pass chain target）、结构体面板的记录（`layout.rs`、`packages/render_lab/shaders/types.wgsl`），以及 `Investigation` trait（`investigation.rs`）。 |

## 包与运行时资源

| 路径 | 作用 |
|---|---|
| [`packages/render_lab/src/`](../packages/render_lab/src/mod.rs) | 标准包的代码，编入实验室，即 `lab::utility`：各项研究共用、不必各自编写的部分，包括画中图及故事按键显示的图像（`inset`）、自检的报告、单帧与测试输入（`selftest`）、包的源码索引及其引用行与源码检出的核对（`sources`）、文本表（`text_table!`），以及演示“播放”动画的采样（`demo`）。 |
| [`lab/src/entity.rs`](../lab/src/entity.rs)、[`lab/src/gizmo.rs`](../lab/src/gizmo.rs) | 场景中查看器可以选中和移动的内容。场景中标为 `movable` 的对象拥有实验室自己的数值（`object.<name>.x`、`.y`、`.z`、`.yaw`、`.scale`，默认值取自场景），对于跟随它们的研究（`Investigation::movable_objects`；烘焙场景的研究不跟随），实验室在 `build_frame` 之后按这些数值摆放这一帧的记录，场景的光源随其对象移动。研究声明由其数值放置的光源和点（`Investigation::entities`：名称、种类、三个位置数值）。操纵器在屏幕上移动选中的对象（箭头、平面方块、绕 +Y 的圆环、缩放手柄，无论远近大小都相同），与滑块一样设置这些数值。 |
| [`lab/src/ui/windows.rs`](../lab/src/ui/windows.rs)、[`lab/src/ui/window_frame.rs`](../lab/src/ui/window_frame.rs)、[`lab/src/ui/scene_window.rs`](../lab/src/ui/scene_window.rs) | 场景、控制和数据窗口可在视口周围停靠或浮动。移动或缩放窗口时，窗框控件发出 `Change::Window`。模型保存更新后的 `ViewerLayout`，可将其写入设置。录制使用固定布局。 |
| [`lab/src/feature/`](../lab/src/feature/mod.rs) | 一个 `Feature` 注册一个标签页或面板及其入口，包括主页按钮和快照页面。`FeatureModel` 保存测验答案等选择，`FeatureView` 保存临时界面状态，并通过查看器的更新流程发送带类型的 `FeatureMsg`。查看器和录制器都使用注册表。包的库可通过 `features` 句柄添加功能。 |
| [`lab/src/investigations.rs`](../lab/src/investigations.rs)、[`lab/src/plugin.rs`](../lab/src/plugin.rs) | 研究来自各个包的库。带代码的包写明它的 `library`（一个 cdylib）和 `negotiate` 符号；加载器在运行时打开这个库，用一个 C 结构体（加载器的接口版本、它的实验室构建，以及一个映射表）调用该函数。这个函数由 `lab::negotiate!` 生成，它把这些信息与自己编译时所用的实验室比对，再按名称把包的方法句柄（`investigations`，以及可选的 `features`）登记到映射表中，就像 Vulkan 加载器与层的协商。针对另一个实验室构建的库会被拒绝，不会被调用。这个结构体还列出包的可选依赖（`[[dependency]]`）和可选导入中不可用的那些（没有安装、在等待、被拒绝，或清单无法读取）；库列出它可以不用的依赖（`optional [..]`），需要其中某个时回答 `WAIT`，它的包就等待，不加载。 |
| [`lab/src/packages.rs`](../lab/src/packages.rs)、[`packages/`](../packages) | 包：实验室的内容以 `packages/` 中的文件夹提供，每个文件夹有一个 `manifest.toml`（与文件夹同名的固定 `id`、显示名称 `name`、作者、联系方式、许可证、它导入的包（`[import]`：`required`，以及 `optional` 的包）、它 `export` 的键、带代码时它的 `library` 和 `negotiate` 符号，以及它 `provides` 的内容：资源集合，和演示——一条旁白时间线及其音频）。实验室在启动时扫描它们，并按导入关系排序。一个包导入的包缺失、在等待或被拒绝时，它自己也等待（导入成环时也等待），其余的包照常加载；清单有误的包被拒绝；可选依赖（`[[dependency]]`：名称和发布它的 https 地址）只标记给包的库，由库在协商中决定能否不用它（研究的旁白就是一个）。可选导入是包在安装时才使用的包：它像导入一样决定加载顺序，在它处于活动状态时，包的内容可以使用它导出的键，包的库可以使用它的 C 函数（`optional imports [..]`、`Import::try_get`）；它不可用时，库要么不用它（`optional [..]`），要么包就等待；用 Lamlet 写的集合（[`lab/src/pipeline/lamlet.rs`](../lab/src/pipeline/lamlet.rs)）把每个可选导入作为一个 `Option`，据此列出它包含的内容，并在包加载的地方重新求值。每个包的 `description-text` 指向描述它的文本键。包用键指代自己的资源，用 `<package>.<key>` 指代其他包的资源，且只能是它导入的包所导出的键。[`render_lab`](../packages/render_lab/manifest.toml) 包含所有研究共用的内容（天空、茶壶、场景、字体、实验室的 WGSL 和文本）；每个研究有自己的包（`Investigation::package`；[`o3de_lighting`](../packages/o3de_lighting/manifest.toml)）。包是自包含的：它的清单、内容、代码（`src/`、`Cargo.toml`）以及它的工具写出的文件（`build/`）都在它的文件夹中；研究的旁白视频是一个单独的包 `<name>_narration`（它的演示 `for` 研究的包，以及 tools/video 写出的时间线和旁白），研究的包也可以在 `lib/` 中附带已构建的库。`render-lab packages` 列出它们，以及它们的状态、缺失的导入、依赖、库和句柄；主页的“包”页面显示同样的内容，已发布的依赖带一个下载按钮。 |
| [`lab/src/pipeline/`](../lab/src/pipeline/mod.rs)、[`lab/src/resources.rs`](../lab/src/resources.rs) | 已构建的包：加载器只读取二进制程序旁边的 `packages/`（`target/release/packages/<name>/`：每个包含清单、资源和库），按完整键（`render_lab.teapot`）读取资源。从源码检出运行时，实验室会先把检出中的包增量构建到那里（[`lab/src/cook.rs`](../lab/src/cook.rs)）：每个资源按类型生成（`file` 和 `directory`：链接；`radiance`：把 HDRI 制作成环境光的各级；`mesh`：把 OBJ 制作成 BVH），只有当它的源文件、参数或处理器改变时才重新生成，因此修改在下次启动时生效。不是从该检出构建的已构建包按原样读取。`render-lab cook` 运行构建并报告结果；`render-lab resources` 列出资源。 |
| [`lab/src/shaders.rs`](../lab/src/shaders.rs)、[`packages/render_lab/shaders.toml`](../packages/render_lab/shaders.toml) | 运行时的 WGSL：包声明的每个 `[[shader]]` 由其 `parts` 依次组成（WGSL 资源或其他 shader；实验室的各 pass 模块以 `render_lab.shader/prelude` 开头），在实验室创建它时组合并由 naga 验证，因此修改后的着色器在下次启动时生效，错误会指出文件和行号。naga 还为结构体面板计算 `wgsl/types` 的布局。 |

## 数值与演示

| 路径 | 作用 |
|---|---|
| [`lab/src/values.rs`](../lab/src/values.rs)、[`lab/src/shader_data.rs`](../lab/src/shader_data.rs)、[`lab/derive/`](../lab/derive/src/lib.rs) | 按键名访问的值：停靠面板、时间轴和故事文件设置的值，每个都带有类型、默认值、范围、单位、标签、名称、颜色和文字。Rust 结构体用 `#[derive(lab::Values)]` 声明它们（相机的 `camera.yaw`、`camera.x` 等；研究的见 `packages/o3de_lighting/src/o3de/lighting/values.rs`）；着色器在 `///` 注释中用 `{@ key=… default=… range=…}` 标签声明其 uniform 结构体的成员，实验室用 naga 读取它们，并每帧打包进缓冲区（标为 `derived` 的成员由研究填写）。这些声明是模式；镜头按键名以各自的类型存储每个值（`ShotState::values`：`state["key"]`、`p`、`set`、`set_value`，向量的分量用各自的键名），并用 serde 与类型化结构体互相转换（`view`、`store`）。时间轴按数值混合它们，开关和索引按其类型取整；时间轴可以把值写成数字、`true`/`false`、向量（`lightPosition=0.4,1.9,0.8`）或选项名，实验室加载时按声明解析（故事的提示通过其词汇写同样的值：`{lightPosition {' 0.4 1.9 0.8}}`、`viewModeNdotl`）。选项值是一个 `#[derive(lab::Choice)]` 枚举，其变体就是选项（`viewMode=ndotl`）：着色器的标签指明它（`choice=ViewMode`），停靠面板列出它的选项，实验室每次加载研究时都会把它的 WGSL 常量写入包中被 git 忽略的 `build/generated/`（着色器组合的一个 `built = true` 资源；构建时的着色器检查在它存在后才检查它）。`render-lab choices` 列出它们。派生的结构体也可以用短键名读写字段（`camera.set_field("yaw", 30.0)`）。`Dock::values`、`Dock::value` 和 `Dock::choice` 根据声明绘制控件；`render-lab values [--label L]` 列出它们。 |
| [`lab/src/demo.rs`](../lab/src/demo.rs) | 以数据描述的演示：研究的包声明其参数（上述的值结构体，或 `params.toml`）、演示的顺序，以及每个演示一个文件（标题、标签、提示、场景、清单、相机，以及它改变的参数，可共用预设），实验室据此构建每个演示的初始状态。演示绘制什么、其停靠面板和 Play 动画仍是研究的代码（示例见 `packages/o3de_lighting/demos/`）。 |

## 工具与构建检查

| 路径 | 作用 |
|---|---|
| [`tools/video/`](../tools/video/README.zh-CN.md) | 旁白视频构建器：旁白、时间线、渲染、封装、字幕、文档和验证。 |
| [`lab/build.rs`](../lab/build.rs)、[`lab/check/`](../lab/check/src/lib.rs) | 每个包的构建检查它自己的着色器（用 naga）和文本表（实验室的构建检查 render_lab）；实验室的构建还为协商计算实验室构建的指纹。它们不生成任何文件。 |

添加新的包见[添加研究](adding-investigations.zh-CN.md)。
