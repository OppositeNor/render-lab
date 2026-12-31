# Changelog

Notable changes to Render Lab. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- MCP experiment tools (#46): `experiment_plan` returns `experiment --dry-run --json`, `experiment_run`
  forwards a task-backed job with progress and cancellation into the server's folder, and
  `experiment_report` returns `tools/experiments/report.py`'s tables as JSON plus its plots and grid as
  PNGs. Plan and run accept a file path, a package resource key, or inline TOML; a short `godot_ssr`
  experiment checks the CLI and MCP runs against each other.

- The Packages page offers one installation prompt you can paste into any MCP-capable agent.

- Packages can provide Python tools. `render-lab tools` reports availability and `render-lab tool mcp` starts the optional stdio MCP server with a private RPC session. See [setup](docs/usage.md#mcp).

- MCP frame graph and resource inspection tools (#43): `frame_graph` returns `graph --json`,
  `pass_source` returns a pass's WGSL as text, `inspect` renders the `viewer-inspect` page as a
  PNG, `dag` and `graph_resources` render the `viewer-dag` and `viewer-resources` pages, and
  `performance` returns GPU time per pass. `render-lab pass-source` and `render-lab performance`
  expose the new text and JSON outputs. Each standalone tool runs the binary once with
  `--package`, leaving the open session's demonstration, values, and camera unchanged.

## [0.1.1] - 2026-12-23

### Added

- `render-lab rpc`: a newline-delimited JSON-RPC 2.0 session over stdin/stdout that keeps one offscreen viewer
  alive (`lab/src/rpc/`, `lab/src/viewer/session.rs`). It opens a demonstration (settled as the snapshot pages are,
  so with the default settings its frames equal `viewer:<demo>`), sets values and the camera through the dock's own paths, steps frames, reads
  the frame, a view, or the inspector's `<node>.<resource>` as base64 PNG or raw RGBA, reports the frame graph and
  GPU time per pass, reloads edited shaders, text, scripts, and scenes, and runs experiments and self-tests as
  cancellable child-process jobs with progress notifications. `describe` publishes every method as JSON Schema, and
  one method table drives both it and the dispatch. Package, investigation, demo, and value names are read at run
  time, so the interface names no package. `docs/usage.md`, `docs/usage.zh-CN.md`, and `tools/rpc_check.py` (the
  GPU checks) document and verify it; the `home --snapshot` page grammar gained `viewer:<demo>?<key>=<value>`.
- `tools/rpc_properties.py`: what every RPC session must hold, checked through the session's own answers over
  every investigation: each value's wrong types, range ends, and refused calls; a demonstration's frames when it
  is reopened, drawn twice, or left and returned to; every inspector read of the frame graph; and each method's
  parameters against its `describe` schema. The CI runs it and `tools/rpc_check.py` on one investigation on
  software Vulkan, and their GPU-free tests on Linux and Windows.
- Package dependencies (#52). Each package has a status, active, waiting, or refused: one whose import is missing,
  waits, or is refused (or that closes an import cycle) waits, and the rest load, instead of the whole scan failing;
  `render-lab packages` (and `--json`) reports each one's status and what it misses, and `render-lab cook` the
  ones that wait or are refused.
- Optional dependencies: a manifest's `[[dependency]]` (a name and an https url) names a package it can do without.
  The negotiation (interface version 3) tells the library which, and which optional imports, are unavailable; `lab::negotiate!`'s
  `optional [..]` names those it does without, and it answers `WAIT` for any other, so its package waits.
- Optional imports: a manifest's `[import]` `optional` list names packages it uses when they are installed. An installed one
  orders the package as an import does; while it is active, the package's content may name its exported keys and
  its library resolve its C functions (`negotiate!`'s `optional imports [..]`, read with `Import::try_get`).
  Unavailable, it is a missing name in the negotiation, and the package still loads.
- Collections in Lamlet: a `.lam` collection's `collection` binding is the TOML collection's record, with each
  optional import an `Option` (`render_lab_imports`); the cook builds what it lists with the checkout's packages, and
  the loader evaluates it again with the packages it finds, mounting only what it lists then.
- The homepage's Packages page (a button on the title card): every package with its status, author, description
  (`description-text`, a text key), what it misses, and a Download button for a published optional dependency.

### Changed

- The Packages page shows the package name above its ID in the list and details panel. In a manifest, set
  `name = "Godot SSR"` and `id = "godot_ssr"`, for example. Older manifests without `id` still load.
  Clients of `packages --json` and the RPC `packages` method should now read the identifier from `id`.
  The `name` field holds the display name.
- A manifest's imports are a table, `[import]`, after its top-level keys: `required`, the packages it imports (what
  `import = [..]` was, a list that may be empty), and `optional`, if given, its optional imports. The old
  `import = [..]` is refused; a built manifest writes it inline (`import = { required = [..], optional = [..] }`),
  and `render-lab packages --json` gives each package's `import` as `{ required, optional }`.
- An investigation's narration is an optional dependency of its package (`[[dependency]] name = "<p>_narration"`),
  replacing the manifest's `narration-url`.
- `Investigation::click` selects nothing by default, so an investigation whose clicks are its scripts' needs no
  override (#58).
- `viewer-autotest` fails before it opens a window when the investigation has no viewer test, and its help says
  which investigations have one (#58).
- A timeline's scene-beat check is shared, `lab::utility::selftest::check_beats` and `frame_fits`, and SDFGI, VoxelGI,
  O3DE, and DDGI use it; their reports are unchanged (#58).

### Removed

- `lab::script::runtime::math_scenes`, which nothing used (#58).

### Fixed

- Frame identity (#55): a local package only the checkout holds no longer makes the pages that list the packages
  differ. `tools/frame_identity.py` gives each binary the packages its checkout publishes and those both checkouts
  hold, through a new variable, `RENDER_LAB_ONLY_PACKAGES`, that leaves the other packages out of the lab's scan and
  cook (unbuilt and unremoved); `report.json` names what it left out.
- Homepage: the credits line waits until the photosensitivity warning is closed. Drawn under the opaque warning,
  its text (the version) moved a glyph-edge pixel of the warning, so a version bump alone changed the frame identity
  check's `page/title` (#11).
- A negative number for an unsigned value (a choice or a count) is refused as outside its range, instead of being
  read as 0 (`values::resolve`); a tiny one that would round or narrow to -0.0 is no exception.

## [0.1.0] - 2026-12-09

### Changed

- Papers: DDGI follows the paper's text alone. Where the text gives no formula or value, the lab makes its own choice
  and says so: the backface weight is the clamped cosine, the Chebyshev test takes small mean and variance biases,
  irradiance below 5% of the display's white is reduced, the test point moves by half the normal and half the view direction,
  and the atlases have no outer border. The Divergence chapter and its demonstration are removed, so the story has ten
  chapters.
- Skills: `new-investigation` and `new-story-paper` refuse code with no license, or with a license that prohibits
  studying it this way (not read, used, or cited); code whose license allows only private implementations goes in a
  local package, after asking the user.

### Fixed

- Windows: a sound's player is stopped with its whole process tree (`lab/src/audio/process.rs`), in a job object that
  also ends it when the lab exits. A package manager's `ffplay` shim, which starts the real `ffplay` as its own child,
  no longer keeps playing — and holding the console window open — after the window closes; the player also starts
  without a console window of its own.
- Windows: the settings file is `%APPDATA%\render-lab\config.toml` (an absolute `XDG_CONFIG_HOME` still wins), so
  **Save and Apply** writes it and the next launch restores the language, the theme, the volumes, and the viewer's
  layout. Windows does not set the `HOME` the lab looked for, so every setting lasted one session; user themes and
  experiment presets now use the same folder. A Windows launch that had `HOME` set (a Git Bash shell) saved its
  settings, themes, and presets in `~/.config/render-lab`; they stay there, so move that folder to
  `%APPDATA%\render-lab` to carry them over.

## [0.0.10] - 2026-12-07

### Added

- Papers: DDGI, the method of "Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields" (Majercik et
  al., JCGT 8(2), 2019), in `packages/paper_ddgi`. It is implemented from the paper as the lab's own WGSL program:
  the trace, surfel shading, Eq. 1's update of irradiance and distance, gutters, and the weighted query. A CPU
  mirror and a selftest check it. The package has a closed room lit through one door with a
  path-traced reference, eleven demonstrations, a Chebyshev math scene, and the experiment `experiments/weights.toml`
  (classic probes, each weight added, fewer probes, against the reference). Its narrated story has eleven chapters
  (English 23.5 min, zh-CN 28.9 min) and is published as the narration package `paper_ddgi_narration`.
- A story beat's explanation density (`density=` on its heading, 0 to 1, 1 when left out) scales the supporting
  animations it needs: one every 6 seconds at 1, none at 0, linear between. The builder writes it into the
  timeline, and `tools/video/check.py --animations` verifies a prepared timeline against it: the animations each
  beat's keys start, each chapter's total, and the longest gap in each beat. `--explain` shows a beat's density and
  share.
- Story reviews: a cold-viewer review names every object in a chapter's stills without the narration, to catch a
  still that misses its sentence's subject or an animated beat that shows no change. Every review's findings go
  into a ledger, `story/reviews/notes.md`, one row each with a severity (P0 to P2), the change, and its status.
  `check.py --notes` checks the ledger against the storyboard and fails on a malformed row or an open P0.
- The frame identity check, `tools/frame_identity.py`, draws the same stills with a base and a head binary and
  compares their decoded pixels. The stills are the homepage's and the viewer's pages, every demonstration of
  either build, and optionally a built timeline's beat midpoints. A still that differs is drawn again alone with
  both binaries, and the boxes where the base disagrees with itself are set aside as noise. It writes `report.json`,
  `report.md`, and difference images. A CI job runs it on every pull request and push to `main` against the commit
  before (report-only for now), and a `Frames: changed` trailer makes differences a report. Pages that print
  measured times (`viewer-dag`, `viewer-experiments`, `viewer-compare`) are only reported.
- A pass chain whose frames build on its `history` may set `warmup` at its shading file's top level: a frame drawn
  alone is first drawn that many times, so it shows what a live view that held still would. A fetch of a program
  buffer finds a pass chain's buffer of that name when the program has none.
- `lab::demo_enum!` generates a package's `Demo` enum (`ALL`, `key`, `of`, `id`) from `Variant => "key"`, and
  `lab::utility::PackageListings` loads a package's listings once and runs the selftests' listing checks. Every
  public package uses them.
- The lab writes what wgpu, naga, and winit log to stderr: warnings and errors by default, `RENDER_LAB_LOG` for
  another level, a repeated warning written once. `WGPU_VALIDATION=1 WGPU_DEBUG=1` turns on the API's validation in
  a release build, its messages in the same log. `BUILD.md` asks for that output with a crash report.
- A contributing guide (issues, pull requests, checks, the automatic review) in English and Chinese, and Chinese
  editions of the docs that had none: the name list rules, acknowledgements, contributors, the video builder's and
  experiment reports' READMEs, the sound licence notice, and each public investigation's README.

### Changed

- The `new-story` guide asks for supporting animations by each beat's explanation density instead of one every 6
  seconds everywhere, so narration-only beats (credits, a paper's title and authors) need none.
- Every story's beats carry an explanation density, and each story's animations follow it: filler cut where a beat
  only orients, animations added where a beat works a mechanism through.
- `check.py --animations` counts an inset's parameters blended or stepped, and leaves out a camera path that floats
  through a whole beat from its first frame.
- O3DE's story is revised to the storytelling standard after sentence-map, cold-listener, native-speaker, and fact
  check reviews in both languages. It corrects how the BRDF texture is built, the shadow casters' biases and cascade
  exclusion, the sky light's lookups, thick and thin transmission, the forward pass's bin, light culling, and SSAO's
  taps.
- SDFGI's GPU voxelizer keeps the largest albedo where objects meet and relights cells by a phase of their
  position, so its frames no longer depend on draw order, and its CPU mirror agrees on every cell's albedo. The
  selftest requires that agreement and runs on software Vulkan in CI. The README records both departures from
  Godot.
- SDFGI: every frame without history starts over, so a still drawn alone no longer carries the probe history of the
  stills before it. Recordings build each frame of a beat on the one before it (`record-history`).
- A math scene's step cut into clips over separate words no longer stops partway: a piece runs on until the clip
  that continues it starts, so a scene only stands at a whole step or where a clip played at its own pace left it.
  `story check --timeline` refuses a piece left partway through a step for more than 0.1 s (`story.clip.held`).
- ReSTIR's zh-CN story anchors four math steps to their Chinese words, so none gets only a fraction of a second.
- Offscreen viewer snapshots advance their clocks by a fixed 1/60 s, so the camera page repeats from run to run. The
  frame-time readout still measures each frame whole, and a snapshot's first frame no longer counts the scene's
  load.
- A mip chain's dispatches (a pass binding one image at two mip offsets, such as SSR's `ssrHiz` and `ssrFilter`) each
  record in a compute pass of their own, which Vulkan's validation requires. Frames are unchanged; the pass's GPU
  time is still one span and rises slightly.
- The skills state each rule once, in the skill that owns it, and no longer repeat what `AGENTS.md` says.
- The four engine packages' `source_index.py` scripts share `packages/render_lab/tools/engine_index.py`; each still
  writes the same `source-index.json`.
- Refactoring with no change to what the code does: the files nearest the size limit split into child modules, and
  the renderer's four read-backs share one map handle (`gpu_read.rs`). CI's clippy checks every target.
- README screenshots of the viewer's current layout.

### Fixed

- A release no longer writes into the build machine's checkout. Generated choice files went there on every launch
  (an error), and `selftest` failed with exit 1. Outside a checkout, `selftest` now works in a folder beside its
  report, named after it (`--report out/o3de.json`: `out/o3de-selftest`).
- The logger no longer panics when stderr is closed (`2>&1 | head`), and its record of repeated warnings is bounded.

## [0.0.9] - 2026-11-23

### Added

- The homepage downloads a missing narrated video: an investigation whose package names where its narration package
  is published (`narration-url`, `{version}` the lab's version) gets a Download button where Watch was, then Restart
  to watch once it is installed. Every download goes through one module (`lab/src/download.rs`, with `curl`): a
  window shows what it is for, the host, and the whole address, and nothing is fetched until the user confirms;
  only plain `https` addresses are taken, kept to HTTPS through redirects. The archive is unpacked safely
  (`lab/src/archive.rs`: no paths out of its folder, no links, CRC-checked, size limits) and installed only if it is
  that investigation's narration package and nothing more: no code, shaders, or overrides.
- A program's raster pass can draw into images of its own (`targets`, in location order, and a `depth` image tested
  as the scene pass's), each cleared before every draw; the graph counts them as the pass's writes and the lint
  checks them. `depth16unorm` is a format.
- A shading without a `[program]` can record with history: `record-history` at the shading file's top level (it
  needs `history`) builds each recorded frame of a beat on the one before it, as a program's `record-history` does.
- The Chinese voice's shared pronunciations (`tools/video/pronunciations-zh.json`, words it misreads in every
  package); a package's `pronunciationsZh` adds to them and wins.

### Changed

- `--package <name>` replaces `--investigation <engine>/<feature>`, which is removed: the lab and the video tools
  name an investigation by its package (`--package godot_voxelgi`; `<package>:<engine>/<feature>` when a package
  holds several). `--list` leads with the package name. `render-lab lamlet ir` and `lamlet vocab` take their
  imports as `--import NAME=PATH`, and the video tools' `--investigation-dir` is `--package-dir`.
- Godot VoxelGI runs at run time what Godot does: the light passes and the dynamic object (drawn in six views, lit,
  shrunk, and plotted on the GPU) are scheduled each frame as `GI::VoxelGIInstance::update` schedules them, and the
  distance field is an R8 3D texture sampled linearly. Its story is revised to the storytelling standard.
- Math transforms reshape a rectangle into the box between its forms.

## [0.0.8] - 2026-11-23

### Added

- Narration packages: each investigation's narrated videos are a package of their own,
  `packages/<name>_narration/`, with no code: its demos (`for = "<name>"`, a new demo field naming the imported
  package whose investigations it narrates) and the timelines and narration tools/video now writes into its `build/`.
  The investigations' packages no longer declare demos, timelines, or narration. The CI's release leaves the
  narration packages out of its platform archives; `tools/publish_narration.py` builds them locally, checks them
  (every file built, each language its own recording, no local path, the lab playing them beside the release's
  packages), and uploads each as `<name>_narration-v<version>.zip`, the same on every platform, with install
  instructions in the release's notes. Without one, the homepage names the archive to unpack inside the packages
  folder in the executable's directory.

### Changed

- `tools/video/build.py` builds what the viewer plays (narration, timeline, captions, documents) and stops; `--video`
  also renders, muxes, and verifies the video file. `--prepare-only` is still accepted.

## [0.0.7] - 2026-11-22

### Added

- Math scenes: a package's scripts may define `Math` hooks, which the lab draws on a canvas (manim's: 8 units
  high, +y up) instead of the 3D scene: formulas by their named parts, text, numbers, shapes, paths, and a frame
  that moves and zooms. A story's beat shows one with `kind=2d math=<name>`, a demonstration with `math = "<name>"`.
  The library `render_lab_math` builds them with manim's techniques, driven by values: fades, writing, growing,
  indicating, crossing out, transforms between matching parts; axes, plots, areas, Riemann sums, seeded samples and
  histograms, bars, braces, probability squares, tables, chance bars, and graphs with computed layouts. An
  investigation whose math scenes never read the frame (`Investigation::math_reads_frame`) pauses its 3D rendering
  under them. A new agent skill, `render-lab-math`, describes it, and `new-story` stages a core formula on it.
- Clips: a package's scripts declare named animations (runtime.lam's `Clip`): tracks of keyframes, motions, or runs
  of an `Animation` hook, composed with `after`, `sequence`, `together`, and others. A story plays one at its own
  pace (`play…`) or stretched over a range of words (`playOver…`); a demonstration names its `clips`, the first its
  Play (`animation = "…"` is refused with what to write instead). `render-lab clips` lists them, and the story check
  warns of a clip nothing plays.
- Viewer: the Animation tab shows a demonstration's clips as a dopesheet; dragging along a clip scrubs it.
- Viewer: a help card (F1 or the toolbar's "?") lists the keys and pointer gestures the current context accepts,
  read from the same table as the viewer's input (`src/bindings.rs`).
- Viewer: task layouts in the Windows menu (Explore, Experiment, Debug) beside the user's own, which "Your layout"
  brings back.
- Experiments: a "Keep changes across demonstrations" checkbox and a status of the session; an "A vs B" table of
  the values A and B set differently (a click filters the dock to one); a measurement marked stale when what it
  measured changes; a question before replacing a file or discarding unsaved work; the wipe's line dragged in the
  viewport (Shift+Left/Right nudge it); Pause A, and a note of what the timings include.
- Fields of study: a package declares a field (`[[provides]] type = "field"`) and others join it (`field =
  "<package>.<key>"`). The homepage's Play opens a folder per field (render_lab declares Computer Graphics, with a
  new icon; packages that join none go to Other), and a series is a folder of its parts.
- Frame: a general `raster` node in a package's `shading.toml` draws the scene's meshes with any vertex and
  fragment entries; `scene`, `prepass`, and `depth-views` are its shorthands, and every investigation's graph is
  unchanged.
- Video: the zh-CN edition speaks Chinese (Qwen3-TTS in one cloned narrator's voice, checked by Qwen3-ASR and timed
  by Qwen3-ForcedAligner; `setup.sh --zh`), each cue firing on the Chinese word it stands before. The voice is the
  0.6B model, six sentences at a time.
- Video: `tools/video/lint.py` measures each edition's narration for the ear (length, commas, colons, openings; 的
  for zh-CN) and reports the sentences over its limits, never failing.
- Snapshots: `--page viewer-timeline@<frame>[+<frames>]` plays a timeline from a frame offscreen; new pages for the
  help card, the Animation tab, the fields page, and the Experiments tab's sessions, staleness, overwrite, wipe
  drag, and pause.
- ReSTIR: chapters 2 to 6's worked examples on the math canvas (importance sampling, RIS's weights and W, weighted
  reservoir sampling and the merge, the alias table, combining reservoirs, rounds of spatial reuse, temporal reuse's
  count, a neighbour's W, and the paper's 1D example of bias), on an example world of 24 lights; lights drawn by
  power from an alias table, as the paper does, and the environment map as a light (`restirEnvironment`).

### Changed

- Viewer: the demonstrations are one menu in the header instead of a row of tabs, so many of them no longer push
  the header's buttons off the window.
- Viewer: the Frame graph tab fills the Controls window, laid out with new layout containers (`src/ui/layout.rs`),
  and each dock tab keeps its own scroll.
- Graph panel: its drawn buttons and grid marks take the keyboard focus (Tab, Enter, Space).
- Scripts: a hook's results are read by type; a colour is runtime.lam's `Color` (a theme colour or `{rgb
  "#rrggbb"}`), checked when the script loads; a number too large for an f32 is refused with its item and field.
- The text check finds a `.lam` file's text keys with the Lamlet parser; a computed key fails the package's build.
- Stories: a formula's `card` and `display` are Bools.
- Godot SDFGI: the CPU mirror voxelizes by rasterizing triangles in the engine's three views, as Godot does, and the
  selftest compares it with the GPU cell by cell; both editions revised after cold-listener and native reviews; each
  chapter ends again on its sources card.

### Fixed

- Graph panel: Full screen opens again (it closed in the same frame), and from the grid too.
- The dock showed a tab opened after a short one in a strip of that one's height.
- A paused scene under a math scene no longer draws an experiment's reference, split panes, the free camera's
  view, or overlaid views.

## [0.0.6] - 2026-11-13

### Added

- Investigations of papers: a source index may name a `paper` (its title, venue, DOI, and the PDF's SHA-256)
  instead of an engine checkout, its entries cited by section and page, and list the `references` a story cites in
  APA style. The sources card, callouts, the Code tab, and the homepage show a paper's sections and pages where an
  engine's show paths and lines; a 2D beat with `references=true` shows the references card; the video's
  verification checks the PDF's hash (`paperEnv` in `video.json`).
- Hardware ray tracing, optional: where the GPU has ray queries (Vulkan), the lab turns them on, builds a BLAS per
  object and a TLAS per frame, and lets a program pass bind it (`resource = "tlas"`, `access = "acceleration"`) and
  trace it with `sceneRayClear` (`render_lab.shader/rays`). A package that needs it says `requires =
  ["ray-tracing"]` in its manifest; elsewhere its investigations are listed as unavailable, with the reason.
  `RENDER_LAB_RAY_TRACING=off` turns it off.
- Papers: ReSTIR (Bitterli et al. 2020), implemented from the paper in a new public package, `paper_restir`: its
  passes in WGSL with a CPU mirror and selftest, demonstrations of RIS, reservoir sampling, spatial and temporal
  reuse, visibility reuse, and the bias and its removal (the paper's 1D example), an experiment that measures each
  method on the machine that runs it, and a narrated story in English and Chinese. The knowledge graph gains
  resampled importance sampling, weighted reservoir sampling, and reservoir reuse.
- Agent skills: the `storytelling` skill is now part of `new-story` (its `references/storytelling.md`, with its
  examples and its whole-story revision procedure beside it), since every story's narration is written with it, and
  so is the guide to teaching a formula (`references/storytelling-formula*.md`).
- Agent skills: `new-story` now holds what every story shares, with two variants: `new-story-engine` (an engine's
  feature, read from its checkout) and `new-story-paper` (a paper's method: reading its contributions, related work,
  and method; checking the authors' code against it; and its chapters, from the introduction to the experiments run
  on the viewer's machine and the references).
- C interfaces between packages' libraries (`lab/src/plugin/abi.rs`): a package's library exports C functions with
  `lab::export!` (each guarded against panics, with a signature beside it) and declares them in an `interface/`
  crate; a package that imports it names them in its `lab::negotiate!`, and the loader hands it the imported
  library, so each import is resolved and its signature checked when the importer loads. `render-lab packages` lists
  what each library resolved. The `packages` skill describes it.
- Video: `render-lab render --codec h264-nvenc` encodes with NVENC (a constant quantiser of `--crf`), and
  `tools/video/build.py --encoder` (`auto`, `nvenc`, `x264`) picks it when FFmpeg can use it.

### Changed

- Rust 1.100 or newer (`rust-version` in every crate): the build relies on Cargo 1.100's layout of `target/`
  (`build/<package>/<hash>/out`), and Cargo refuses an older toolchain with that message.
- The loader opens the packages' libraries in the packages' order, each after the libraries of the packages it
  imports; a package whose imported library is refused is refused too, with the reason down the chain, and a cycle
  of imports is reported with its path. The negotiation is interface version 2 (it hands a library its imports); a
  library of another version is refused: rebuild it.
- Godot SDFGI imports Godot VoxelGI's area-light integral and omni-light falloff through VoxelGI's C interface
  instead of keeping a copy; its selftest reports the same values.
- Helpers several packages copied are the lab's: `lab::utility::parallel::par_map`, `lab::utility::program`'s
  dispatch helpers, and `selftest::Report::write`.

### Removed

- Dead code found by an audit: the `lamlet deck` command, the terrain's heightmap source, the dock's unused record
  and struct-panel controls, and the video tools' JSON-string forms of `animate` and the highlights (typed data
  only).

### Fixed

- A source index whose commit is shorter than twelve characters no longer panics the header and the sources card.
- A package's library built before a change to render_lab's code, the lab's derive macros, or the versions of the
  lab's dependencies is now refused ("built against another build of the lab") instead of loading against them.
- Windows: with Cargo 1.100 the binary could not start, because the build put the standard library's DLL and the
  themes in the wrong folder.
- Commands that draw frames (`home`, `render`, `selftest`, `experiment`) refuse an investigation that cannot run on
  the machine, and say why.
- ReSTIR's video: each recorded frame builds on the one before it (temporal reuse, as in the live view).

## [0.0.5] - 2026-11-10

### Added

- Size limits: a Rust or Python function holds at most 100 lines and a file at most 1400. Clippy's
  `too_many_lines` is denied in every crate (`clippy.toml`), and `tools/check_sizes.py` checks files and Python
  functions, in CI.
- A package's live scripts now fail to load when a function of their own looks like a hook but has the wrong
  signature (it returns a hook's list but takes what no hook takes, or it is generic); the error names the
  parameters a hook takes. Helpers whose names start with `_` are exempt.
- The camera's sway (`swayYaw`, `swayPitch`) is available to every story.

### Changed

- Refactoring: functions over 100 lines and files over 1400 lines split into named steps and child modules across
  the lab, the public packages, and `tools/video/build.py`, without changing what a frame shows.
- Hard-to-follow parts of function bodies in the lab, the packages, and the tools now carry one-line comments, and
  `AGENTS.md` sets the rules for them.
- Godot SDFGI, Godot SSR, and O3DE lighting: every chapter has supporting animations scaled to its narration
  length, with new demonstrations, views, and clickable picks for the mechanisms the narration names (each with a
  selftest round trip), and narration revised after cold-listener and native reviews in both languages.
- Godot VoxelGI: more supporting animations in chapters 1, 5, and 8.
- O3DE lighting: the hair's longitudinal lobes are ported from `HairLightingEquations.azsli` (credited in
  `THIRD_PARTY.md`), and the lab illustrates the parts the port does not run.

### Fixed

- The performance panel's chart again starts below its headline numbers.
- SDFGI chapter 1 now says that its passes run on the GPU.

## [0.0.4] - 2026-11-08

### Added

- Testing acknowledgements and shared rules for listing names in alphabetical order.

### Changed

- Project copyright notices now credit both OppositeNor and Render Lab Contributors, including the homepage and
  documentation.
- The video builder writes `chapters.txt` as timestamp/title lines for video descriptions, using `H:MM:SS` for
  videos of at least an hour.
- The `new-story` guide now scales supporting animations with narration length, requires every named mechanism to
  be shown, and avoids narration gaps longer than about 12 seconds without supporting animation. It calls for full
  video builds only when requested or when delivering a story.

### Fixed

- A wrongly lit rim at smooth-mesh silhouettes. Back-face normal flips now follow the triangle's side instead of
  treating smooth normals that lean away from the eye as back faces.

## [0.0.3] - 2026-11-07

### Added

- A `storytelling` skill for coding agents (`.agents/skills/storytelling`): how a sentence orders what is known and
  what is new, how sentences chain, how a passage builds an idea, and a sentence map that finds and fixes what is
  hard to follow. Its references hold worked examples, the faults a revision finds most, and the procedure for
  revising a whole story's narration (reviewing at scale, editing sentences that carry cues, keeping the Chinese
  edition in step). The `new-story` skill requires it whenever narration is written or revised, and its
  cold-listener review flags a sentence that loses the thread.

### Changed

- The narration of the Godot SSR, VoxelGI, and SDFGI stories and the O3DE lighting story, revised sentence by
  sentence in both editions: overloaded sentences split, names given after what they name, bridges at topic turns,
  purposes next to their steps, and one word kept for one thing.
- SDFGI: the narration now says that the lab's port adds no sky ambient light, which is why its shadows are black
  without SDFGI; chapter 10's budget is 175 seconds.
- The Rust code is formatted with rustfmt (`rustfmt.toml`), and CI checks it (`cargo fmt --all --check`).

## [0.0.2] - 2026-11-07

### Fixed

- macOS: the release binary failed to start (`dyld: Library not loaded: …/target/release/deps/liblab.dylib`).
  macOS builds now use `-C rpath`, so the lab's library is named `@rpath/liblab.dylib` and is found beside the
  binary rather than at the build machine's path (`.cargo/config.toml`, and `RUSTFLAGS` in CI).

### Changed

- CI: the macOS release package fails if the binary or any package library links a library by a path outside
  `@rpath` and the system, and runs `render-lab --list` from the packaged folder.
- CI: release artifacts are named `package-<platform>`, and the release collects only those, not the render
  diagnostics.

## [0.0.1] - 2026-11-07

First release: Linux (x86_64), Windows (x86_64), and macOS (Apple Silicon) packages.

[Unreleased]: https://github.com/OppositeNor/render-lab/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/OppositeNor/render-lab/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/OppositeNor/render-lab/compare/v0.0.10...v0.1.0
[0.0.10]: https://github.com/OppositeNor/render-lab/compare/v0.0.9...v0.0.10
[0.0.9]: https://github.com/OppositeNor/render-lab/compare/v0.0.8...v0.0.9
[0.0.8]: https://github.com/OppositeNor/render-lab/compare/v0.0.7...v0.0.8
[0.0.7]: https://github.com/OppositeNor/render-lab/compare/v0.0.6...v0.0.7
[0.0.6]: https://github.com/OppositeNor/render-lab/compare/v0.0.5...v0.0.6
[0.0.5]: https://github.com/OppositeNor/render-lab/compare/v0.0.4...v0.0.5
[0.0.4]: https://github.com/OppositeNor/render-lab/compare/v0.0.3...v0.0.4
[0.0.3]: https://github.com/OppositeNor/render-lab/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/OppositeNor/render-lab/compare/v0.0.1...v0.0.2
[0.0.1]: https://github.com/OppositeNor/render-lab/releases/tag/v0.0.1
