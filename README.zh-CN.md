# Render Lab

[![CI](https://github.com/OppositeNor/render-lab/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/OppositeNor/render-lab/actions/workflows/ci.yml)

[English](README.md) | 简体中文

<p align="center">
  <img src="media/o3de-attenuation-radius.jpg" alt="O3DE 的 simple point light：它在书房中的辐照度以热力图显示，在衰减半径处降为零，旁边是衰减公式及其数值" width="100%">
</p>

一个让 **AI 编程智能体研究、重新实现并演示渲染算法**的实验室。把游戏引擎的源码或一篇论文交给智能体，它就按实验室的技能从头做到尾：
在代码中研究功能，或在论文中研究方法；用 WGSL 重新实现它，并配上核对各个 pass 的 CPU 镜像；再制作交互式演示和旁白视频，逐步展示其中的数据。
每一条论断都能追溯到引擎源码的某一行或论文的某一段。

每项这样的**研究**（investigation）在预先准备的数据上重建一个引擎功能或一篇论文的方法，
既在实验室的交互式查看器中运行，也在实验室逐帧录制的旁白视频中呈现。

> [!WARNING]
> Render Lab 仍处于非常早期的开发阶段。它的 API 与格式（`Investigation` trait、包清单、故事板与脚本的词汇、命令行）
> 可能会有很大变化，且不会事先通知或提供迁移方式。

它使用 Vulkan（或 wgpu 选用的 Windows 上的 Direct3D 12、macOS 上的 Metal）上的 **wgpu 30.0.1**、**winit 0.30.13**、**egui 0.37** 和 **WGSL** 着色器。

<p align="center">
  <img src="media/home-select.jpg" alt="主页的选择页面：引擎与功能、功能简介、讲解视频的章节和演示，在书房之上的磨砂玻璃卡片上" width="49%">
  <img src="media/o3de-point-light.jpg" alt="O3DE 在一点上的 forward pass：一盏 simple point light 照亮的书房，带有物体标注、各项光照和滑块" width="49%">
</p>
<p align="center">
  <img src="media/o3de-tiled-light-culling.jpg" alt="O3DE 的分块光源剔除：每个屏幕 tile 中的光源数量与被照亮的书房并排，旁边是剔除公式和所检查 tile 的深度分箱" width="49%">
  <img src="media/o3de-ggx-specular.jpg" alt="O3DE 的 GGX 高光：一个金属球及其 N、L、V、H 向量和高光波瓣，旁边是 D、G、F 公式及其数值" width="49%">
</p>

## 用 AI 智能体做研究

仓库是为编程智能体准备的。[`AGENTS.md`](AGENTS.md) 是所有智能体遵循的规则，[`.agents/skills/`](.agents/skills) 中的技能
（Agent Skills 布局，Claude Code 通过 `.claude/skills/` 中的链接使用）逐步指导每一类任务。一个请求就能让智能体完成整项研究：

1. **研究。** 对引擎，智能体在记录下的提交上阅读该功能的源码，并写出源码索引，把每一步对应到文件和行号。对论文，它阅读贡献、
   相关工作和方法；有作者代码时，逐步核对代码与论文，并记录每一处分歧。
2. **重新实现。** 它把功能的各个 pass 移植到 WGSL，配上 CPU 镜像和比较两者的自检，并把一帧声明为渲染图，其读写与着色器相互核对。
3. **演示。** 它制作交互式演示：可调的数值、可检查的帧图和可测量的实验。它还用中英文写出旁白故事：动画按旁白的字词触发，
   公式在数学画布上逐步推演，最后附上测验。
4. **审查与验证。** 它对照源码核实旁白，确保构建没有警告，运行测试和帧一致性检查，并查看它所改动内容的离屏渲染。

| 技能 | 指导 |
|---|---|
| `new-investigation` | 新研究、移植到 WGSL、它的演示，以及其论断要达到的精度标准 |
| `new-story`、`new-story-engine`、`new-story-paper` | 旁白故事：大纲、句子、提示（cue）、审查和两种语言版本 |
| `render-graph` | 一帧的 pass 与资源、检查器和帧图 |
| `render-lab-math` | 数学场景：画布上的公式、函数图、表格和图 |
| `render-lab-lamlet` | Lamlet 写的分镜和实时脚本 |
| `experiments` | 对比、参数扫描、消融，以及质量与开销的测量 |
| `knowledge-graph` | 故事需要的前置知识和它的观众 |
| `packages` | 清单、资源、库和加载 |

研究某个引擎的功能时，可以这样告诉智能体：

```text
Please investigate on <investigation-topic>, for <engine-name>. The source of the engine is at <engine-source-path>.
Please utilize <source-index-utility-name> for indexing code.   (optional)
```

只有许可证允许发布衍生代码的引擎才能放入公开仓库，详见 `AGENTS.md`。

研究一篇论文时：

```text
Please investigate on <paper-title>. The paper is at <pdf-path>. Its source code is at <code-path>.   (optional)
```

论文的故事用六类章节讲述，从引言和相关工作，到在你的机器上运行的实验和参考文献。

## 仓库内容

共享的实验室（主页、设置，以及研究所依赖的代码），以及那些许可证允许发布其衍生代码的引擎的研究和论文的研究：

- **Open 3D Engine：光照模型**（[`packages/o3de_lighting/src/o3de/lighting`](packages/o3de_lighting/src/o3de/lighting/README.zh-CN.md)）。O3DE 26.05 的 Atom 渲染器如何照亮
  一帧，其着色器代码已移植到 WGSL，并按默认管线的方式运行：depth pre-pass、分块光源剔除、太阳的级联阴影及其屏幕空间缓冲、forward pass
  及其五个 target、材质模型与各光照模型的 BRDF、BRDF 纹理与多重散射补偿、基于图像的光照与反射 probe、SSAO、透射，以及地形。
- **Godot Engine：SDFGI**（[`packages/godot_sdfgi/src/godot/sdfgi`](packages/godot_sdfgi/src/godot/sdfgi/README.zh-CN.md)）。Godot 4.7 的 Forward+
  渲染器如何计算有符号距离场全局光照：级联与滚动、体素化、jump-flood 距离场、遮挡、光照注入与反弹、probe 追踪及其历史、八面体 probe 贴图和屏幕 pass。
- **Godot Engine：屏幕空间反射**（[`packages/godot_ssr/src/godot/ssr`](packages/godot_ssr/src/godot/ssr/README.zh-CN.md)）。Godot 4.7 的 Forward+ 渲染器如何反射屏幕上的内容：
  法线与粗糙度 pre-pass、半分辨率降采样、Hi-Z 金字塔、追踪及其验证、上一帧颜色、粗糙度滤波、双边解析和 opaque pass 的混合。
- **Godot Engine：VoxelGI**（[`packages/godot_voxelgi/src/godot/voxelgi`](packages/godot_voxelgi/src/godot/voxelgi/README.zh-CN.md)）。Godot 4.7 的 Forward+
  渲染器如何计算其烘焙体素全局光照，按引擎的默认细分在 CPU 上逐步复现：烘焙的 octree 与距离场、单元格的记录、光照、mip 与反弹 pass、
  动态物体路径，以及移植到 WGSL 的逐像素锥体追踪。

- **论文：ReSTIR**（[`packages/paper_restir/src/paper/restir`](packages/paper_restir/src/paper/restir/README.zh-CN.md)）。按论文实现的
  Bitterli 等人 2020 年的时空 reservoir 重采样：对每个像素的光源候选做流式 RIS，再做可见性、时间和空间复用（有偏与无偏），
  以 WGSL 通道在有 64 盏移动灯的房间中运行，每个通道都与 CPU 镜像核对，并重画了论文关于偏差的一维例子。

- **论文：DDGI**（[`packages/paper_ddgi/src/paper/ddgi`](packages/paper_ddgi/src/paper/ddgi/README.zh-CN.md)）。按论文实现的
  Majercik 等人 2019 年的动态漫反射全局光照：探针网格每帧追踪光线，混合进八面体辐照度图集和距离图集（公式 1），再用背面、
  Chebyshev 可见性和三线性权重读取，以 WGSL 通道在一个只从门口透光的封闭房间中运行（追踪、着色、更新、边框和查询
  通道都与 CPU 镜像核对），并在数学画布上逐步演示 Chebyshev 检验。

一个本仓库不提供的可选模块可以向 `packages/` 加入它自己的本地包（各有自己的 Cargo 工作区）。没有它时，实验室只包含公开的研究。

## 快速开始

构建要求、离线缓存和验证命令见 [BUILD.md（中文版）](BUILD.zh-CN.md)。在仓库根目录运行：

```bash
cargo build --release --locked
cargo run --release -- --list
cargo run --release
```

主页的**开始**打开已安装的研究，**设置**调整语言、主题、音量和显示选项。详细操作见[使用 Render Lab](docs/usage.zh-CN.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [构建](BUILD.zh-CN.md) | 要求、依赖、本地缓存、验证，以及资源和声音 |
| [使用 Render Lab](docs/usage.zh-CN.md) | 主页、设置、查看器布局、命令和旁白视频入口 |
| [实验与测量](docs/experiments.zh-CN.md) | A/B 对比、质量指标、GPU 耗时、帧图和离屏实验 |
| [前置知识与公式](docs/learning-content.zh-CN.md) | 知识图谱、观众层次和公式标签 |
| [架构与代码导览](docs/architecture.zh-CN.md) | 共享实验室、包、资源、着色器和数值声明 |
| [添加研究](docs/adding-investigations.zh-CN.md) | Investigation 库、协商、着色和 pass 链 |
| [添加 MCP 功能](docs/adding-an-mcp-feature.zh-CN.md) | Python 包、RPC 工具及测试 |
| [视频构建器](tools/video/README.zh-CN.md) | 分镜、检查、旁白、时间线、字幕和录制 |
| [实验报告](tools/experiments/README.zh-CN.md) | 结果表格、图表和图像网格 |
| [贡献指南](CONTRIBUTING.zh-CN.md) | issue、pull request、检查和自动审查 |

## 许可证

Render Lab 以 [MIT 许可证](LICENSE) 发布，版权所有 © 2026 OppositeNor 和 Render Lab Contributors。
随附的字体、茶壶模型、环境光、声音以及 vendor 的 crate 保留各自的条款；见 [`THIRD_PARTY.md`](THIRD_PARTY.md)。

## 致谢

感谢每一位帮助改进 Render Lab 的人。
见[致谢](ACKNOWLEDGEMENTS.zh-CN.md)。
