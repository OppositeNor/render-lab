# Render Lab

[![CI](https://github.com/OppositeNor/render-lab/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/OppositeNor/render-lab/actions/workflows/ci.yml)

English | [简体中文](README.zh-CN.md)

<p align="center">
  <img src="media/o3de-attenuation-radius.jpg" alt="O3DE's simple point light: its irradiance across the study room as a heat map, fading to zero at the attenuation radius, beside the falloff formula and its values" width="100%">
</p>

A lab where **AI coding agents investigate rendering algorithms, reimplement them, and demonstrate them**. Give an
agent a game engine's source or a paper, and it follows the lab's skills from start to finish. It researches the
feature in the code or the method in the paper, reimplements it in WGSL with a CPU mirror that checks its passes, and
builds an interactive demonstration and a narrated video that show the data step by step. Every claim is traced back to
a line of the engine's source or a passage of the paper.

Each such **investigation** rebuilds one engine feature or one paper's method on prepared data. It runs in the lab's
interactive viewer and in narrated videos that the lab records frame by frame.

> [!WARNING]
> Render Lab is at a very early stage of development. Its APIs and formats (the `Investigation` trait, the package
> manifest, the storyboard and script vocabulary, the command line) may change a lot, without notice or migration
> paths.

It uses **wgpu 30.0.1** on Vulkan (or, where wgpu picks them, Direct3D 12 on Windows and Metal on macOS), **winit 0.30.13**, **egui 0.37**, and **WGSL** shaders.

<p align="center">
  <img src="media/home-select.jpg" alt="The homepage's selection page: an engine and a feature, its description, its narrated video's chapters, and its demonstrations, on frosted glass over the study room" width="49%">
  <img src="media/o3de-point-light.jpg" alt="O3DE's forward pass at a point: the study room under one simple point light, with labelled objects, the lighting terms, and the sliders" width="49%">
</p>
<p align="center">
  <img src="media/o3de-tiled-light-culling.jpg" alt="O3DE's tiled light culling: the number of lights in each screen tile beside the lit room, with the culling formulas and the inspected tile's depth bins" width="49%">
  <img src="media/o3de-ggx-specular.jpg" alt="O3DE's GGX specular: a metallic sphere with its N, L, V, and H vectors and specular lobe, beside the D, G, and F formulas and their values" width="49%">
</p>

## Investigating with AI agents

The repository is set up for coding agents. [`AGENTS.md`](AGENTS.md) holds the rules every agent follows, and the
skills in [`.agents/skills/`](.agents/skills) (the Agent Skills layout, linked from `.claude/skills/` for Claude Code)
guide each kind of task through its steps. One request takes an agent through the whole investigation:

1. **Research.** For an engine, the agent reads the feature in the engine's source at a recorded commit and writes a
   source index that maps each step to its file and line. For a paper, it reads the contributions, the related work,
   and the method, and when the authors' code is available, checks it against the paper and records each divergence.
2. **Reimplementation.** It ports the feature's passes to WGSL, together with a CPU mirror and a self-test that compare
   them, and declares the frame as a render graph whose reads and writes are checked against the shaders.
3. **Demonstration.** It builds interactive demonstrations with values to tune, a frame graph to inspect, and
   experiments to measure. It also writes a narrated story in English and Chinese, with animations cued to the
   narration's words, formulas worked on a math canvas, and a quiz.
4. **Review and validation.** It fact-checks the narration against the source, builds without warnings, runs the
   tests and the frame identity check, and looks at offscreen renders of what it changed.

| Skill | Guides |
|---|---|
| `new-investigation` | A new investigation, a port to WGSL, its demonstrations, and the precision standard its claims meet |
| `new-story`, `new-story-engine`, `new-story-paper` | The narrated story: outline, sentences, cues, reviews, and both editions |
| `render-graph` | A frame's passes and resources, the inspector, and the frame graph |
| `render-lab-math` | Math scenes: formulas, plots, tables, and graphs on the canvas |
| `render-lab-lamlet` | Storyboards and live scripts in Lamlet |
| `experiments` | Comparisons, sweeps, ablations, and measurements of quality and cost |
| `knowledge-graph` | The prerequisites a story needs and its audience |
| `packages` | Manifests, resources, libraries, and loading |

To start an investigation of an engine's feature, ask an agent:

```text
Please investigate on <investigation-topic>, for <engine-name>. The source of the engine is at <engine-source-path>.
Please utilize <source-index-utility-name> for indexing code.   (optional)
```

Only engines whose license allows publishing derived code belong in the public repository; see `AGENTS.md`.

To investigate a paper:

```text
Please investigate on <paper-title>. The paper is at <pdf-path>. Its source code is at <code-path>.   (optional)
```

The paper's story is told in six kinds of chapter, from the introduction and the related work to experiments run on
your machine and the references.

An agent can also drive the lab you are watching: while it runs, the desktop lab listens on a local endpoint that only
your own account can reach, and an agent can open demonstrations, set values, read frames, and show you captions and
animations. Each agent names itself, and a robot in the window's upper left corner lists the agents connected
(Config → Agents turns remote control off). See
[Remote control](docs/usage.md#remote-control-agents-driving-the-lab-you-are-watching).

## What this repository contains

The shared lab (the homepage, the settings, and the code an investigation builds on) and the investigations of engines
whose license allows publishing code derived from them, and of papers:

- **Open 3D Engine: Lighting model** ([`packages/o3de_lighting/src/o3de/lighting`](packages/o3de_lighting/src/o3de/lighting/README.md)). How O3DE 26.05's Atom
  renderer lights a frame, with its shader code ported to WGSL and run as its default pipeline does: the depth
  pre-pass, tiled light culling, the sun's cascaded shadows and their screen-space buffer, the forward pass and its five
  targets, the material model and the BRDF of its lighting models, the BRDF texture and multiscatter compensation,
  image-based light and reflection probes, SSAO, transmission, and terrain.
- **Godot Engine: SDFGI** ([`packages/godot_sdfgi/src/godot/sdfgi`](packages/godot_sdfgi/src/godot/sdfgi/README.md)). How Godot
  4.7's Forward+ renderer computes signed distance field global illumination, followed on the CPU at the engine's sizes:
  the cascades and their scrolling, voxelization, the jump-flood distance field, occlusion, light injection and bounce,
  probe tracing and its history, the octahedral probe maps, and the screen pass, ported to WGSL.
- **Godot Engine: screen-space reflections** ([`packages/godot_ssr/src/godot/ssr`](packages/godot_ssr/src/godot/ssr/README.md)). How
  Godot 4.7's Forward+ renderer reflects what is on screen, its passes ported to WGSL and mirrored on the CPU: the
  normal-roughness pre-pass, the half-size downsample, the Hi-Z pyramid, the trace through it, its validation and
  last frame's colour, the roughness filter, the bilateral resolve, and the opaque pass's blend.
- **Godot Engine: VoxelGI** ([`packages/godot_voxelgi/src/godot/voxelgi`](packages/godot_voxelgi/src/godot/voxelgi/README.md)). How
  Godot 4.7's Forward+ renderer computes its baked voxel global illumination, followed on the CPU at the engine's
  default subdivision: the bake's octree and distance field, the cells' records, the light, mip, and bounce passes, the
  dynamic-object path, and the per-pixel cone trace, ported to WGSL.

- **Papers: ReSTIR** ([`packages/paper_restir/src/paper/restir`](packages/paper_restir/src/paper/restir/README.md)).
  Bitterli et al.'s 2020 spatiotemporal reservoir resampling, implemented from the paper: streaming RIS of each
  pixel's light candidates, visibility, temporal, and spatial reuse, biased and unbiased, in WGSL passes over a room
  of 64 moving lights, each pass checked against a CPU mirror, and the paper's 1D example of bias redrawn.

- **Papers: DDGI** ([`packages/paper_ddgi/src/paper/ddgi`](packages/paper_ddgi/src/paper/ddgi/README.md)).
  Majercik et al.'s 2019 dynamic diffuse global illumination, implemented from the paper: a grid of probes tracing
  rays every frame, blended into octahedral irradiance and distance atlases (Eq. 1), and read with the backface,
  Chebyshev visibility, and trilinear weights, in WGSL passes over a closed room lit through its door (the trace,
  shading, update, gutter, and query passes checked against a CPU mirror), and Chebyshev's test worked on the math
  canvas.

An optional module, not provided in this repo, can add local packages of its own to `packages/` (each with its own Cargo
workspace). Without it the lab runs with the public investigations alone.

## Quick start

See [BUILD.md](BUILD.md) for requirements, offline caches, and verification. From the repository root:

```bash
cargo build --release --locked
cargo run --release -- --list
cargo run --release
```

The homepage's **Play** opens installed investigations; **Config** sets the language, theme, volumes, and display options.
See [Using Render Lab](docs/usage.md) for the controls.

## Documentation

| Document | Contents |
|---|---|
| [Build](BUILD.md) | Requirements, dependencies, local caches, verification, assets, and sound |
| [Using Render Lab](docs/usage.md) | Homepage, settings, viewer layout, commands, and narrated videos |
| [Experiments and measurements](docs/experiments.md) | A/B comparison, quality metrics, GPU timings, frame graph, and headless runs |
| [Prerequisites and formulas](docs/learning-content.md) | Knowledge graph, target audience, and formulas |
| [Architecture and code map](docs/architecture.md) | Shared lab, packages, resources, shaders, and value declarations |
| [Adding an investigation](docs/adding-investigations.md) | Investigation libraries, negotiation, shading, and pass chains |
| [Adding an MCP feature](docs/adding-an-mcp-feature.md) | Proposed adapter, worked example, and tests |
| [Video builder](tools/video/README.md) | Storyboards, checks, narration, timelines, captions, and recording |
| [Experiment reports](tools/experiments/README.md) | Result tables, plots, and image grids |
| [Contributing](CONTRIBUTING.md) | Issues, pull requests, checks, and the automatic review |

## License

Render Lab is released under the [MIT License](LICENSE), copyright © 2026 OppositeNor and Render Lab Contributors.
Bundled fonts, the teapot mesh, the environment, the sounds, and the vendored crates keep their own terms; see
[`THIRD_PARTY.md`](THIRD_PARTY.md).

## Acknowledgements

Thanks to everyone who has helped improve Render Lab.
See [Acknowledgements](ACKNOWLEDGEMENTS.md).
