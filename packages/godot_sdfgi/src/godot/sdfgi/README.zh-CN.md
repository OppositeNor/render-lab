# Godot Engine: SDFGI

[English](README.md) | 简体中文

Godot 的 Forward+ 渲染器如何计算**有符号距离场全局光照**：从 Godot 源码（4.7.2-stable，提交记录在
[`source-index.json`](../../../source-index.json) 中）读出，并在实验室中按引擎自己的尺寸跟随实现：四个级联，每个 128³ 个
单元（第一个级联的单元为 0.2 m），每个级联 17³ 个探针，每个探针每帧八条射线，历史为 30 帧。这一帧在 GPU 上运行 Godot 自
己的 pass（[`gpu.rs`](gpu.rs)、`shaders/sdfgi_gpu_*.wgsl`，作为一个实验室程序：体素化、跳跃泛洪与 STORE、光照、探针射线
与存储）；随后深度预 pass 和屏幕收集（[`shaders/sdfgi_shading.wgsl`](../../../shaders/sdfgi_shading.wgsl)，
`sdfgi_process` 的 WGSL 移植）用这些 pass 写入的探针图照亮房间。与 Godot 一样，只有级联的更新和剔除在 CPU 上运行。演示的
读数来自同样步骤的 CPU 模型（[`voxels.rs`](voxels.rs)、[`occlusion.rs`](occlusion.rs)、[`light.rs`](light.rs)、
[`probes.rs`](probes.rs)、[`sim.rs`](sim.rs)），每个都逐行跟随引擎的着色器或 C++ 函数，自检用它们与 GPU pass 比较（为
此，[`shaders/sdfgi_passes.wgsl`](../../../shaders/sdfgi_passes.wgsl) 移植了光照 pass、探针射线和探针存储）。

## 演示展示的内容

| 按键 | 演示 | 跟随的 Godot 代码 |
|---|---|---|
| 1 | 带 SDFGI 的房间 | `RenderForwardClustered::_render_scene`，Environment 的 SDFGI 设置 |
| 2 | 跟随相机的级联 | `GI::SDFGI::create`、`SDFGI::update` |
| 3 | 脏区板块、它的几何体和它的光源 | `get_pending_region_data`、`RendererSceneCull::_scene_cull`、`render_static_lights` |
| 4 | 体素化房间 | `RenderForwardClustered::_render_sdfgi`、`MODE_RENDER_SDF`（scene_forward_clustered.glsl） |
| 5 | 距离场 | sdfgi_preprocess.glsl：跳跃泛洪和 `MODE_STORE`，按 `render_region` 的调度 |
| 6 | 一个探针的遮挡 | sdfgi_preprocess.glsl `MODE_OCCLUSION` |
| 7 | 体素中的光照 | sdfgi_direct_light.glsl（动态和静态 pass）、`update_light`、`pre_process_gi` |
| 8 | 一个探针追踪距离场 | sdfgi_integrate.glsl `MODE_PROCESS`、`update_probes` |
| 9 | 一个探针的八面体图 | sdfgi_integrate.glsl `MODE_STORE`、`store_probes` |
| 0 | 为一个像素着色 | gi.glsl `sdfgi_process`、`sdfvoxel_gi_process` |

每个演示在结构体面板的位置上都有一个**读数**：它展示的记录（逐字段列出，附其位），或它这一步的数值，由 CPU 模型计算。**
步骤参数**（在停靠栏中）移动相机，逐趟运行体素化器的 pass，单步执行跳跃泛洪，扩大遮挡壳层，选择一帧照亮哪四分之一的单
元，滚动一个静态光源，增加若干帧的射线，并移动被检查的像素。

## 发现

看起来像引擎缺陷的行为，从代码中读出，并在实验室能做到之处于其 CPU 模型上测量（自检复现了 F1、F2、F4、F26 和 F27）；所有
这些连同证据都列在 [`story/research.md`](../../../story/research.md) 中：

- 每次滚动与保留的单元重叠时，静态光照都会再次加到这些单元上（F1）。
- 静态光源列表按级联编号存储，却按在脏区列表中的位置读取（F2）。
- 在均匀天空下，探针的辐照度约亮了 4/π 倍（F4）；八面体图在纹素角上写入，却在纹素中心读取（F5）；雾从不应用 y 缩放
  （F6）。
- 75 % 的 y 缩放实际是 1.5 倍的系数（高度的三分之二，F3），而光照距离是在这个压扁的空间中测量的（F27）；面光源注入的辐射
  度是前向 pass 的两倍（F26）。
- 默认射线数是 8，而不是其设置名称所说的 16（F7）；探针只在深度预 pass 内更新（F8）。
- 在 4.7.2-stable 中，探针着色器的天空定义与其绑定不匹配（F25，已在 4.8 beta 中修复）。

## 实验室的简化

- 体素按引擎的方式光栅化，GPU 和 CPU 镜像都一样：房间的网格，在三个正交视图中，双面，没有深度测试。当两个物体的片元落在
  同一个单元中时，Godot 保留最后到达的那个；GPU 移植版（原子取最大值，所以反照率图像是 R32Uint）和 CPU 镜像都保留打包后
  最大的反照率字，因此静帧不依赖调度顺序（自检会检查位置、反照率和朝向）。
- 动态光照阶段每帧只重新照亮每第 N 个单元时，Godot 取实心单元列表里的每第 N 项，列表顺序由 GPU 的原子操作决定；GPU 移植版
  取位置相位 `(x + 3y + 5z) % N` 等于本帧相位的单元，所以无论顺序如何，重新照亮的都是同一批单元。CPU 镜像和光照演示保留
  Godot 的列表顺序。
- SDFGI 跟随一个停在房间中心的相机；查看器的相机只负责观看。世界从创建起以默认设置运行 60 帧；屏幕 pass 读取它的图。
- 粗糙度低于 0.2 时的镜面步进没有实现；所有粗糙度都使用探针的辐亮度。
- 天花板面板代表一个动态 AreaLight3D（范围 10 m，衰减 2，能量选择为使 Godot 的前向 pass 与实验室的直接光一致），它的网格
  不参与体素化。
- 纹理以全精度权重采样；探针的天空是全分辨率的实验室环境（Godot 读取 mip 2）；`hashf3` 的 `sin` 在 CPU 上以 f32 求值，因
  此探针的射线旋转与 GPU 上的不同。
- 滚动后在整个级联上重新计算遮挡，而 Godot 只重新计算新板块接触到的窗口；记录以读数显示，不在结构体面板中。

## 文件

| 文件 | 内容 |
|---|---|
| `mod.rs` | `Investigation`、它的场景着色 |
| `model.rs` | 级联：创建、更新、脏区 |
| `voxels.rs` | 体素化、跳跃泛洪、STORE、滚动 |
| `occlusion.rs` | 遮挡 pass 及其打包 |
| `light.rs` | 光照 pass、面光源的 LTC 积分、阴影步进 |
| `probes.rs` | 探针射线、SH 历史、八面体存储、探针滚动 |
| `sim.rs` | 按引擎顺序的各帧、静态光源剔除、收敛后的世界 |
| `screen.rs` | 屏幕 pass（WGSL 移植的 CPU 镜像） |
| `demos.rs`、`shot.rs`、`controls.rs`、`values.rs` | 演示、它们的数值、停靠栏 |
| `selftest.rs` | 检查 |
| `source_index.py` | 从源码检出写出 `source-index.json` |

## 验证

```sh
cargo run --release -- --package godot_sdfgi selftest --report /tmp/sdfgi.json
python3 packages/godot_sdfgi/src/godot/sdfgi/source_index.py
python3 tools/video/build.py --package godot_sdfgi --snapshots-only
python3 tools/video/build.py --package godot_sdfgi
```
