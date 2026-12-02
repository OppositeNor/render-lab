# Open 3D Engine：光照模型

[English](README.md) | 简体中文

O3DE 的 Atom 渲染器如何照亮一帧，读自 O3DE 源码（26.05，引擎版本 2.6.0，提交记录在
[`source-index.json`](../../../source-index.json) 中），并在实验室中重建。场景着色
[`shaders/standard_lighting.wgsl`](../../../shaders/standard_lighting.wgsl) 是 O3DE 着色器代码的 WGSL 移植，按 O3DE 默认
的 `MainRenderPipeline` 的方式运行：深度预 pass；分块光源剔除（`LightCullingTilePrepare`、`LightCulling`、
`LightCullingRemap`）；太阳的四级级联阴影贴图（绘制到实验室的深度视图中）以及带深度感知模糊的 `FullscreenShadow` pass；
前向 pass 写入 O3DE 的五个目标（漫反射和高光 RGBA16F，albedo 和 specularF0 RGBA8，带两个标志的有符号八面体法线
RGB10A2），并把模板参考值作为数据写出；然后是作为计算 pass 的 `DiffuseGlobalFullscreen`、各个反射 pass（全局天光和探
针）、`ReflectionComposite`、SSAO 和 `DiffuseSpecularMerge`。[`brdf.rs`](brdf.rs) 在 CPU 上镜像着色，供读数和自检使用；
[`cascades.rs`](cascades.rs)、[`culling.rs`](culling.rs)、[`ibl.rs`](ibl.rs)、[`reflections.rs`](reflections.rs)、
[`ssao.rs`](ssao.rs)、[`decals.rs`](decals.rs) 和 [`transmission.rs`](transmission.rs) 则为各自的部分遵循引擎的算术。

视频背后的故事（研究、大纲、演示、评审）在 [`story/`](../../../story) 中。

## 演示展示了什么

| 演示 | 展示内容 | 所遵循的 O3DE 代码 |
|---|---|---|
| room | 太阳和一盏点光源照亮的书房；五个目标、模板、这一帧的各个阶段（`forwardStage`） | `PixelShader`、`EvaluateLighting_ForwardPass`、`DiffuseSpecularMerge` |
| culling | 24 盏点光源、各个分块、深度掩码、分箱和列表 | `LightCullingTilePrepare`、`CullPointLight`、`LightCullingRemap`、`LightCullingTileIterator` |
| surface、decals | 金属度工作流、粗糙度、高光抗锯齿、遮蔽；贴花 | `SetAlbedoAndSpecularF0`、`CalculateRoughnessValues`、`CalculateSpecularAA`、`ApplyDecal` |
| specular、diffuse、clearcoat、multiscatter、pointlight | GGX 的 D、G、F；漫反射响应；清漆层；BRDF 查找纹理和多次散射；衰减窗口 | `SpecularGGX`、`DiffuseLambertian`、`ClearCoatSpecular`、`BRDFTextureCS`、`GetMultiScatterCompensation`、`SimplePointLightUtil_PBR` |
| cascades | 太阳的各级级联，在房间宽阔的场地上渲染，以及全屏阴影缓冲区 | `UpdateBorderDepthsForSegments`、`CalculateShadowViewAabb`、`SnapAabbToPixelIncrements`、`ComputeShadowCoords`、`GetShadowCascadeRange`、`FullscreenShadow`、`FastDepthAwareBlur` |
| ibl、reflections | 全局天光的立方体贴图；两个反射探针、它们的模板、权重和视差 | `GetIblDiffuse`、`ReflectionGlobalFullscreen`、`ReflectionProbeRenderOuter`/`Inner`、`ApplyParallaxCorrectionOBB` |
| ssao | SSAO 的各个阶段和一个像素的 52 个采样（`ssaoSamples`） | `SsaoCompute`、`FastDepthAwareBlur`、`DepthUpsample`、`ModulateTexture` |
| transmission | 一个由太阳从背后照亮的 EnhancedPBR 茶壶，厚与薄两种，其厚度来自级联 | `GetBackLighting_Default`、`TransmissionKernel`、`GetThickness` |
| terrain | 实验室的丘陵按 `TerrainPBR_ForwardPass` 着色地形的方式着色，使用 O3DE 的 CPU 顶点法线（`terrainO3deNormal`） | `TerrainPBR_ForwardPass`、`TerrainMeshManager` 法线 |

图像种类（故事按键显示的 GPU 视图，`render-lab --package o3de_lighting images`）：`chainTarget`（任一前向目标、深度或模
板）、`tileGrid`、`lightList`、`cascadeMap`、`shadowBuffer`、`cubemap`、`brdfLut`、`ssaoStage`。每个视图都圈出被检视的点
（`pickShown`）；点击视图或场景即可选取它（`pickPixel` 和 `scene`，script/picks.lam）。被检视点处的向量和波瓣由
script/overlay.lam 根据 CPU 镜像的像素（`script.rs`）绘制。

## 实验室省略了什么

- 4x MSAA（O3DE 的默认是 2x）；模板参考值作为数据传递。
- 级联在实验室的深度视图中使用反向深度（存储的值是 1 - O3DE 的深度）；阴影缓冲区是取整到 8 位的浮点数。只移植了 None 滤
  波（PCF、ESM、聚光灯和点光源阴影以及图集只做说明，不渲染）。
- IBL 和探针的立方体贴图由实验室根据它的天空和房间生成，使用 O3DE 的滤波和尺寸。
- 简单点光源和球形光源以外的光源类型、SSS pass、漫反射探针网格、SSR 和毛发只做说明，不运行。
- 地形是实验室的 97 x 97 高度场，没有 O3DE 的扇区、LOD、clipmap 以及宏观和细节材质。
- 实验室的世界是 Y 轴向上（O3DE 的是 Z 轴向上）。

## 文件

| 文件 | 内容 |
|---|---|
| `mod.rs` | `Investigation`、pass chain（目标、缓冲区、pass、深度视图） |
| `values.rs`、`shot.rs`、`demos.rs`、`controls.rs` | 数值、演示和 Play、帧和读数、停靠栏 |
| `actions.rs` | 选取及其点击处理 |
| `brdf.rs` 及其他镜像 | 引擎算术的 CPU 副本 |
| `selftest.rs` | 验证套件 |
| `source_index.py` | 根据源码检出写出 `source-index.json` |
| `../../../shaders/` | 移植（`standard_lighting.wgsl`）和图像种类（`views_*.wgsl`） |
| `../../../video/` | 故事板、它的译文、图示、`video.json` |

## 视频

```sh
python3 tools/video/build.py --package o3de_lighting --prepare-only
python3 tools/video/build.py --package o3de_lighting
python3 tools/video/build.py --package o3de_lighting --lang zh-CN
```

## 验证

```sh
cargo run --release -- --package o3de_lighting selftest --report o3de.json
python3 packages/o3de_lighting/src/o3de/lighting/source_index.py   # after changing an entry or moving to another O3DE commit
```

`selftest` 把每一个 BRDF 项、立方体贴图查找、完整像素、BRDF 纹理和渲染出的帧与 CPU 镜像比较；检查能量守恒和白炉不变量；
检查选取能够往返还原；渲染每一个演示。
