# Render Lab Agent Guide

Render Lab is a Rust/wgpu/WGSL program for rendering demonstrations and experiments, organised as investigations of
game-engine features. `README.md` describes the shared lab.

**If the optional `commercial` module (its local packages in `packages/`; not provided in this repo) is
present, read every `AGENTS.md` inside them before working on anything else.** It is never published, and nothing published may reflect what it holds.

## Rules

- **Never publish engine source, or code derived from it, unless the engine's license allows it.** Work on an engine
  whose license does not allow it belongs in the optional `commercial` module, which stays local (ignored by git). Keep
  anything derived from such an engine's source out of the shared lab (`lab/`, `packages/render_lab`); cite published
  methods (papers, talks) by their publication.
- **Nothing outside the `commercial` module reflects what is inside it.** Published files (everything `git` would
  publish) may know only that an optional module, not provided in this repo, can add local packages to `packages/`.
  They must not name, describe, or mirror its contents: no engine or feature names, no code, records, shaders,
  parameters, text keys, comments, or file names that exist for it. What it needs from the lab goes through generic
  extension points (the `Investigation` trait, the viewer's `Feature`s, a package's library and negotiation, its imports and overrides) that any
  investigation could use. Its investigations are packages of their own in `packages/` (code, content, and a Cargo
  workspace of their own, so the published `Cargo.lock` never names them), ignored with a pattern in
  `.git/info/exclude`; lab code only they use stays in those packages. Local-only ignore patterns go in
  `.git/info/exclude`, not `.gitignore`.
- **Open-source engines are published.** The Open 3D Engine (Apache-2.0 or MIT) is investigated in `packages/o3de_lighting/`, which
  is public; code ported from it keeps O3DE's copyright and is credited in `THIRD_PARTY.md` (MIT). Its source is
  wherever the user keeps it: ask the user (or read `O3DE_SOURCE_DIR`); read it, never modify it. Public investigations do not depend on, cite, or name
  the commercial ones.
- **Layering.** The lab (`lab/`, a Rust dylib the binary and every package's library link) must not depend on an
  investigation; everything feature-specific reaches it through the `Investigation` trait (including an investigation's
  own scene shading, `SceneShading`), from the libraries the loader opens at run time. The binary (`src/main.rs`) only
  runs the lab. The lab has no code that only one investigation uses; it builds the same with or without the optional module.
- **Where a change goes.** Add a user or agent action as a `Change` in `lab/src/viewer/msg.rs`. Validate it in
  `viewer/model/update.rs` and map each `Refusal` to its RPC error kind in `rpc/backend.rs`. Ask the runtime to
  perform I/O with an `Effect`. Input, RPC, the clock, scripts and the shader watcher are controllers. Panels and
  RPC queries read `&Model`. Only `update` changes it. The homepage has its own `HomeModel`, `HomeMsg` and
  `home_update`.
- **Packages are self-contained.** Everything a package is lives in its directory: its manifest, content, code
  (`src/`, `Cargo.toml`, `build.rs`), and what its tools write (`build/`, git-ignored: timelines, narration, video
  builds). A package's library is a cdylib that depends on the lab, and on crates the lab depends on with the lab's
  versions and no more features (so every crate shares one build of the lab), and defines its negotiation with
  `lab::negotiate!` (`lab/src/plugin.rs`). It may also come built, in its `lib/`. The one exception: a package may
  depend on another's `interface/` crate (its `repr(C)` types and imports), to call the C functions that package's
  library exports, if its manifest imports it (`lab/src/plugin/abi.rs`; the `packages` skill). A package whose import
  is missing waits and the rest load; one it can do without is an optional `[[dependency]]`, which its negotiation
  names (`optional [..]`) or waits for; one it uses when installed is an optional import, `[import]`'s `optional` (its keys named from a
  Lamlet collection's `some` branch, its C functions `optional imports [..]`; unavailable, its negotiation names it
  `optional` or waits).
- **Both builds stay clean.** `cargo build --release --locked --offline` (the binary, the lab, and the public packages)
  must produce no warnings, and so must each local package's own workspace, built after it
  (`cargo build --release --locked --offline --manifest-path packages/<name>/Cargo.toml`); the public part alone (the
  files `git` would publish, plus `vendor/`) must also build without warnings.
- **Platform-specific code lives in `lab/src/platform/`** (the settings folder, the local clock, file locks, process
  trees, the remote endpoint and its peer check). The rest of the lab uses its portable API and has no `cfg(unix)`,
  `cfg(windows)` or `cfg(target_os)` of its own; the exceptions are wgpu's backend features in `Cargo.toml` and tests
  of platform behaviour.
- Make the smallest change that solves the problem; do not refactor unrelated code. Do not modify `vendor/`.
- Shaders are WGSL; do not introduce Slang or SPIR-V passthrough.
- Content is in packages: each source package a directory of `packages/` with a `manifest.toml` (name, author, license, `[import]`
  (`required` and `optional`), `export`, optional `[[dependency]]`s, a `description-text`, its `library` and `negotiate` symbol if it has code, and what it `provides`: resource collections and demos;
  the format is in `lab/src/packages.rs`, a collection's in `lab/src/pipeline/mod.rs`). `render_lab` is the lab's own;
  an investigation names its package with `Investigation::package`. The loader reads only the built packages beside the
  binary (`target/release/packages/<name>/`: manifest, resources, library), which every launch from a checkout first
  brings up to date with their sources (`lab/src/cook.rs`, incrementally); resources are read through
  `lab::resources` by full key (`render_lab.font/dejavu-sans`), not with `include_bytes!`; a package's content
  names another package's resources as `<package>.<key>`, only of a package it imports and only keys that package exports.
  Shaders (`[[shader]]` modules, lab/src/shaders.rs), scripts (Lamlet the lab runs live: a package's `script/<name>`
  overlays, readouts, click handlers, actions, and animations, lab/src/script/runtime.rs), text tables, listings, source indexes, scenes
  (`packages/render_lab/scenes/`), demonstrations (a package's `params.toml` and `demos/`, lab/src/demo.rs), and
  narrated timelines (a narration package's demos, `packages/<name>_narration/`) are such content: an edit shows on the next launch, without a rebuild. Nothing
  a scene needs is read before it plays (lab/src/loading.rs).
- On-screen text is a key (`group-name`: Fluent ids have no dots) in the package's `text/en.ftl` and `text/zh-CN.ftl` (Project Fluent, loaded at run time), read with `tr("key")` (or `tr_with("key", args!(name = value))` for a message with variables, `{ $name }` in both languages). Formulas and code names in text are Fluent function calls, `{ FORMULA("LaTeX") }` and `{ CODE("Name") }` (lab/src/rich_text.rs). The package's build.rs (the lab's, for render_lab) fails on a key missing from a language, variables that differ between languages, an unknown key, or an unused one. The one exception is what an agent sends: its caption (`caption.show`, src/remote/caption.rs) and its name (`hello`, src/rpc/agents.rs), runtime input shown as given in a keyed message.
- Python: type-annotate parameters and returns, `X | None` unions, concrete generics. Rust: follow the surrounding code,
  formatted by rustfmt (`cargo fmt --all`, `rustfmt.toml`); no Rust lint or formatter of our own.
- **Comments in function bodies.** Where a chunk of Rust or Python is hard to follow (a branch, a loop, a step of a
  long function), a `//` (`#`) comment of one line, two at most, says what it does. A branch's or loop's comment is
  the first line of its body (`if …: # …`, `for … { // …`), not above its header; one that covers every arm of a
  `match` goes above it. Write it as `new-story`'s `references/storytelling.md` writes a sentence: start from what the reader has (the
  variable, the step before), end on what is new, tell a process in verbs, and give the purpose. State only what the
  code does; a reason comes from the engine's source or the lab's code, never a guess. Code that reads plainly needs
  none, and on-screen listings (`pseudocode/`) are left as they are.
- **Size limits.** A Rust or Python function holds at most 100 lines (blank and comment lines aside), a Rust or Python
  file at most 1400. Clippy's `too_many_lines` checks Rust's functions (denied in every crate's lints, the local
  packages' too; `clippy.toml`); `tools/check_sizes.py` checks the files and Python's functions. Split a long function
  into named steps (a struct of what they share, when they share much), a long file into child modules (`foo.rs` and
  `foo/<part>.rs`); never raise the limits or allow the lint.
- Delegate investigation and research tasks (code surveys, source lookups, reading across files) to subagents when
  your environment has them, on a cheaper model when you can choose one (Sonnet; Haiku for simple lookups). Keep
  design, edits, and final checks with the main agent. Without subagents, do the same research yourself, one
  explicitly scoped question at a time, and write each finding (with file, symbol, and line) into the task's
  working notes before the next. Either way, verify a delegated finding before building on it.

## Coordinate system

The lab's conventions (`lab/src/camera.rs`); a port converts an engine's own where it reads them.

- **World:** right-handed, **+Y up**, in metres. The orbit camera's yaw turns about +Y; at yaw 0 it looks down -Z.
- **View space:** right-handed, the camera looking down -Z (glam's `rh::view::look_at_mat4`).
- **Clip space:** wgpu's, depth in [0, 1] and NDC +Y up (glam's `rh::proj::directx::perspective`).
- **Reversed Z:** the near plane (0.03 m) is at depth 1, the far plane (1000 m) at 0, so nearer is greater. Depth
  targets clear to 0 and test with `Greater` / `GreaterEqual` (`lab/src/pipelines.rs`, `lab/src/renderer/encode.rs`).
  Check which way a depth conversion runs before blaming lighting or shadows.
- **Pixels and textures:** origin at the top left, y down (wgpu). NDC y runs the other way, so mapping between them
  flips y; so do overlays placed in y-up units (an inset's `Marker.at`, `packages/render_lab/src/inset.rs`).

## How deep a task goes

Match the workflow to what the change can break, not to how many files it touches. The skills' full pipelines are
for the last level; each skill says what the levels mean for its tasks (a "Choose the depth" table, or "Checks, by
change").

1. **Local change** (one cue, one source-index line, one pass's reads, one script hook, one value): find what reads
   the thing you change, make the smallest correct change, run the targeted checks the skill names, and look at the
   offscreen render of what it changes.
2. **Chapter or subsystem change** (a chapter rewritten, a demonstration added, a pass restructured, a package's
   format): also re-verify the technical claims it touches against the engine's source, check the content,
   resources, and behaviour beside it, and run the investigation's tests and visual reviews.
3. **New investigation, new story, or major redesign**: the skill's whole pipeline (research, implementation,
   review, validation).

Raise the level when a small change reaches an invariant: a narrated fact or `inspect` text (verify it against the
checkout), anything in `lab/` or `packages/render_lab` (every investigation's frames, the frame identity check
below), the public/local boundary (the public build), a storyboard's form or its reader (`tools/video/compare.py`),
or text keys (both languages). These are never skipped because a change is small.

## Validation

From this directory (set `CARGO_HOME=$PWD/.cache/cargo`):

```sh
cargo fmt --all                                             # format the Rust code with rustfmt (rustfmt.toml; --check in CI); a local package: --manifest-path packages/<name>/Cargo.toml
cargo build --release --locked --offline                    # the binary, the lab, and the public packages' libraries
cargo test --release --locked --offline --workspace         # the unit tests (the loader, its negotiation, text, formulas)
cargo clippy --release --locked --offline --workspace --all-targets   # clippy, functions of at most 100 lines among its lints; a local package: --manifest-path packages/<name>/Cargo.toml
python3 tools/check_sizes.py                                # files of at most 1400 lines, Python functions of at most 100
python3 tools/rpc_check.py --all                            # the RPC session's checks (GPU): open/step/read, values, graph/perf, reload, jobs
python3 tools/rpc_check.py --all --transport listen         # the same, spoken on the remote endpoint `rpc --listen` names in its discovery file
python3 tools/rpc_check.py --attach                         # the desktop lab in a window (`home --remote on`; needs a display) driven on its endpoint
python3 tools/rpc_check.py --attach --headless              # the same lab headless (`home --window headless`: offscreen, no display; what the CI runs)
python3 -m unittest tools/test_rpc_check.py                 # the RPC check's file names and UTF-8 text, without a GPU (its Windows tests skipped elsewhere)
python3 tools/rpc_properties.py --all                       # what any RPC session holds (GPU): every value's errors and range ends, reopening and switching, every inspector read, each method's schema (`--transport listen`: on the endpoint)
python3 -m unittest tools/test_rpc_properties.py            # its values and parameter sets, without a GPU
python3 tools/frame_identity.py --base <baseline>/target/release/render-lab --head target/release/render-lab --out /path/to/dir   # the frame identity check (below)
cargo run --release -- home --autotest /path/to/home.json   # the homepage's controls, offscreen (its own settings file)
cargo run --release -- home --snapshot /path/to/home.png    # the title screen as a PNG, offscreen; look at it
cargo run --release -- home --snapshot /path/to/fields.png --page fields   # the fields page: a folder per field of study (a package's `type = "field"`)
cargo run --release -- home --snapshot /path/to/loading.png --page loading   # the viewer's loading page, offscreen, while a scene loads
cargo run --release -- home --snapshot /path/to/starting.png --page starting # the homepage's loading page, while the title's scene loads
cargo run --release -- home --snapshot /path/to/viewer.png --page viewer     # the viewer offscreen: its windows (viewer:<demo> for one demonstration; viewer-timeline: a timeline playing, its bar)
cargo run --release -- home --snapshot /path/to/played.png --page viewer-timeline@25456+60   # the timeline played in the viewer from a frame, one frame per render; the last one saved
cargo run --release -- home --snapshot /path/to/diagram.png --page viewer-diagram   # a timeline paused on a 2d scene with an image: its panel, zoomed
cargo run --release -- home --snapshot /path/to/sources.png --page viewer-sources   # a timeline paused on a 2d scene's sources card
cargo run --release -- --package o3de_lighting selftest --report /path/to/o3de.json   # O3DE: the WGSL port against its CPU mirror
O3DE_SOURCE_DIR=/path/to/o3de python3 packages/o3de_lighting/src/o3de/lighting/source_index.py   # O3DE: rewrite its package's source-index.json from the source (asks where it is without the variable)
python3 tools/video/build.py --package o3de_lighting --snapshots-only   # the video's timeline and one still per beat; look at them
python3 tools/video/check.py --package godot_ssr --explain c1-adds      # one beat: its sentences, cues in source order, the channels each writes and takes over (frames once prepared)
python3 tools/video/check.py --package godot_ssr --animations          # its prepared timeline's animations against each beat's explanation density (`density=`): each chapter's count, each beat's longest gap
python3 tools/video/lint.py --package godot_ssr --lang zh-CN           # the narration measured for the ear (length, commas, colons, openings; 的 for zh-CN): a report, the sentences over its limits
python3 tools/video/build.py --package godot_ssr --preview c1-adds --cached-audio-only   # one beat's stills: each cue, the frame before it, motion and blend ends
python3 tools/video/build.py --package o3de_lighting                    # the narration and timeline the viewer plays (no video)
python3 tools/video/build.py --package o3de_lighting --video            # also the full video (~15 min, GPU; run it in the background)
python3 tools/video/build.py --all [--video]                                  # every package's narration (or video), in all its languages, one after another (GPU; background)
python3 tools/publish_narration.py v<version>                                 # a release's narration packages: built, checked, uploaded to the tag's release (after the CI publishes it)
python3 -m unittest tools/video/test_markup.py tools/video/test_presentation.py tools/video/test_compare.py tools/video/test_lint.py tools/video/test_speech_zh.py tools/video/test_density.py tools/video/test_notes.py   # cue attributes, the storyboard format (a Lamlet presentation; the lab built first), the comparison, the narration lint, the Chinese narration's timing, the animation check by density, the review notes ledger
python3 tools/video/compare.py save /tmp/before; python3 tools/video/compare.py /tmp/before /tmp/after   # every edition's prepared outputs unchanged by a change (after build.py --all --prepare-only each time)
cargo run --release -- lamlet toml packages/render_lab/scenes/study-room.lam studyRoom   # a Lamlet content file's binding as the TOML the lab reads
python3 tools/lamlet_fmt.py --check                                           # every tracked .lam file laid out (without --check: lays them out)
cargo run --release -- --package godot_voxelgi story keys               # the keys a storyboard's cues may set: its vocabulary, as `render-lab lamlet vocab` reads them
cargo run --release -- --package godot_sdfgi story schema              # the same keys with type, unit, range, default, doc; and what the vocabulary leaves out, with the `attr` that writes it
cargo run --release -- --package o3de_lighting script check             # its package's scripts (script/*.lam) checked, and their hooks (`script stubs`: what they import)
cargo run --release -- formulas --check packages/o3de_lighting/text/en.ftl    # typeset a file's formulas against the lab's limits
cargo run --release -- i18n --check                                           # every text table per language: missing keys, fallbacks, texts left in English, characters the fonts lack
cargo run --release -- --package o3de_lighting values                   # the keys the dock, timelines, and stories set (shader tags, derived structs)
cargo run --release -- --package o3de_lighting choices                  # the choices (enums) and their options; the lab writes their WGSL constants into build/ itself
cargo run --release -- --package godot_sdfgi actions                    # the actions a story runs (`{run "…"}` with `run.<arg>`, `{stop "…"}`) and their arguments
cargo run --release -- --package paper_restir clips                      # the clips its scripts declare (a story's play/playOver, a demonstration's Play): each one's length and tracks
cargo run --release -- --package godot_sdfgi images                     # the images it publishes for a story to show (`{inset "…"}`; a PNG resource is one too), and its shaders' GPU image kinds (`imageFrom`) with their parameters
cargo run --release -- home --snapshot /path/to/perf.png --page viewer-performance   # the performance panel (GPU time per pass), its most expensive pass called out
cargo run --release -- home --snapshot /path/to/free.png --page viewer-free         # the free camera on (C): the main camera and its view cone seen from beside it, its own view in a corner
cargo run --release -- home --snapshot /path/to/code.png --page viewer-code:<listing>@<tag>   # the Code tab on a listing, its tag lit (blocks; --listing-style text for the text view)
cargo run --release -- home --snapshot /path/to/download.png --page select-download   # the narration download's confirmation over the selection page (RENDER_LAB_PACKAGES at a release-like folder; select-download-install: a real download, installed there)
cargo run --release -- home --snapshot /path/to/prereq.png --page viewer-prerequisites   # the Prerequisites tab, the knowledge graph in the panel (viewer-knowledge: zoomed onto a level topic; viewer-knowledge-graph: full screen; viewer-knowledge-compact: full screen, only the topics its context needs; select-knowledge: over the homepage)
cargo run --release -- --package godot_sdfgi knowledge                  # the knowledge graph and the audience: checked, and its split (--known, --levels)
cargo run --release -- --package o3de_lighting graph                    # the frame's render graph: passes in order, reads and writes (checked against the WGSL), lifetimes, engine passes (--json, --dot)
cargo run --release -- home --snapshot /path/to/graph.png --page viewer-graph   # the frame graph in the panel, the inspector on what the costliest pass writes
cargo run --release -- home --snapshot /path/to/inspect.png --page "viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&…]"   # a resource right after a node, in the inspector
cargo run --release -- home --snapshot /path/to/dag.png --page "viewer-dag[:<demo>][@<node>,…]"   # the frame graph as a DAG, each pass's result on its card (viewer-dag-full: full screen)
cargo run --release -- home --snapshot /path/to/res.png --page "viewer-resources[:<demo>][@<node>,…]"   # every resource of the frame as a card, as the frame leaves it (viewer-resources-full)
cargo run --release -- home --snapshot /path/to/src.png --page viewer-source:<node>   # the full-screen DAG, that pass selected, the WGSL it is compiled from beside it
cargo run --release -- home --snapshot /path/to/layout.png --page viewer-layout   # the viewer's windows moved, docked, and resized by the pointer; the layout written to layout.toml beside it
cargo run --release -- home --snapshot /path/to/camera.png --page viewer-camera   # the camera's modes driven through the viewer's input and checked: drag orbits, Shift-drag pans, right-held flies (WASD, Q/E on world Y, wheel speed)
cargo run --release -- home --snapshot /path/to/remote.png --page viewer-remote   # remote control's live host offscreen: a client on the endpoint opens, steps, reads the frame, is refused an unknown view and an experiment
cargo run --release -- home --snapshot /path/to/scene.png --page "viewer-scene[:<entity>][@move|rotate|scale]"   # the Scene window open, an entity selected (object.teapot, value.lightX), its gizmo dragged
cargo run --release -- home --snapshot /path/to/anim.png --page "viewer-animation[:<demo>][@<clip>=<seconds>]"   # the Animation tab: the demonstration's clips as a dopesheet, a clip scrubbed to a time
cargo run --release -- home --snapshot /path/to/exp.png --page viewer-experiments   # the Experiment button's viewer: the Experiments tab (viewer-compare: a reference, a wipe, a measurement)
cargo run --release -- home --snapshot /path/to/quiz.png --page viewer-quiz:<n>@<letter>   # the Quiz button's viewer: question n answered with that choice (none: unanswered; past the last: the score)
cargo run --release -- --package godot_voxelgi experiment godot_voxelgi.experiment/cones-and-bias --out /path/to/dir   # a research experiment headless (--dry-run lists its runs; GPU)
python3 tools/experiments/report.py /path/to/dir                              # its report: tables, plots, image grid
python3 -m unittest tools/experiments/test_report.py                          # the report's tests
cargo run --release -- --list                                                 # the packages that hold investigations (the values --package takes), with each one's path and title
cargo run --release -- packages                                               # the packages: status and what each misses, metadata, imports, exports, libraries and their handles, demos, series
cargo run --release -- series                                                 # the series (investigations as the parts of one story): parts in order, and each part's audience knowing what the parts before it teach
cargo run --release -- resources                                             # the built packages' resources: file size, or not built yet
cargo run --release -- cook                                                  # build the checkout's packages beside the binary, and report it
```

The video builder is described in `tools/video/README.md`. Run one GPU job at a time. The zh-CN edition
(`--lang zh-CN`) needs the English edition built first, and `packages/o3de_lighting/video/storyboard.zh-CN.lam` must keep one sentence per
English sentence.

To check the public build, copy the files `git ls-files --cached --others --exclude-standard` lists (with `cp -P --parents`, so
links stay links) into an empty directory, link `vendor/` into it, and build there.

The frame identity check, after any change to `lab/` or `packages/render_lab` (or a restructuring that must not change
what a frame shows): build the commit before the change as the baseline in a `git worktree` on disk beside the checkout
(`git worktree add --detach ../render-lab-baseline <commit>`: `HEAD` for uncommitted edits, `HEAD^` for one committed
change; `vendor/` linked into it), then run `tools/frame_identity.py` with both binaries. Each sees only the packages
both checkouts can: a local package only the checkout holds is left out of both (its pre-change sources copied into
the baseline compare it too). It draws the homepage's and the viewer's pages and every demonstration (`--pages`, `--demos`;
`--package` narrows the demonstrations, `--page-package` picks the investigation the pages show) and, with `--timeline
<path>`, a built timeline's beat midpoints (a dozen or more per investigation; the baseline needs the same timeline),
and compares the decoded pixels, not the PNG files. Some frames vary from run to run (a measured CPU-time readout,
viewport noise): it draws a mismatch again alone with both binaries and leaves out the box where the baseline disagrees
with itself; look at `diff/` and `report.md` before calling what remains a regression. The CI runs it on every pull
request and push to `main` (public packages, pages and demonstrations, report-only for now); a commit that means to
change frames says so with a `Frames: changed` trailer.

## Skills

Task guides for coding agents are in `.agents/skills/<name>/SKILL.md` (the Agent Skills layout), with detail they load
only when a step needs it in `references/` beside them; `.claude/skills` holds one link per skill to it for Claude
Code. All are published. Load the skill that owns the task; load another only where the table says it is required.

| Task | Skill | Also required | Useful |
|---|---|---|---|
| A new investigation; porting an engine's shader; a source index, listing, formula, demonstration, value, or Play animation; verifying an investigation's claims against the engine | `new-investigation` | `packages` (a new package) | `render-graph`, `experiments` |
| Researching, outlining, writing, reviewing, or revising an investigation's narrated story | `new-story` | its variant: `new-story-engine` (an engine's feature) or `new-story-paper` (a paper's method); `new-investigation` (its precision standard), `render-lab-lamlet` (when writing cues) | `knowledge-graph` |
| Investigating a paper: reading it, its contributions and related work, its authors' code against it, its story's chapters | `new-story-paper` | `new-story`, `new-investigation` | `experiments` (its Experimentation chapter) |
| How an explanation is written: a sentence's known and new parts, the chain between sentences, a passage's shape; finding and fixing a passage that is hard to follow (narration, explanatory on-screen text) | `new-story` (its `references/storytelling.md`) | | |
| Understanding or teaching a non-trivial mathematical formula in a narrated story or paper reading; repairing an equation beat that is hard to follow | `new-story` (its `references/storytelling-formula.md`) | `new-story-paper` for papers | `render-lab-lamlet` for cues |
| A storyboard's syntax or cues, a package's live scripts (`script/*.lam`), the runtime library, `render_lab.lam`, the lab's Lamlet code | `render-lab-lamlet` | the pinned `lamlet` / `lamlet-present` skills it names | `new-story` (what a story should say and show) |
| A pass, target, buffer, volume, history, or program of a frame; the lint's refusals; the inspector, graph panel, DAG | `render-graph` | | `experiments` (`[inspect]`) |
| A math scene: a worked formula, a calculation, a plot, a table, or a graph on the canvas (`kind=2d math=`); the math library `render_lab_math` | `render-lab-math` | `render-lab-lamlet` (scripts) | `new-story` (`references/storytelling-formula.md`) |
| Topics, chapter requirements, an investigation's audience, the Prerequisites tab | `knowledge-graph` | | `new-story` (costing a story's level) |
| Comparing settings, sweeps, ablations, quality or cost measurement; making an engine setting tunable | `experiments` | | `render-graph` |
| A manifest, collection, resource, key, override, demo entry, a package's library and negotiation, local packages, packing, loader errors | `packages` | | |
| Driving the lab over RPC (a session, the desktop lab's endpoint, demonstrating in the user's window), an RPC client, or a change to the RPC interface | `render-lab-rpc` | | `experiments` (jobs), `render-graph` (inspector targets) |

Validate the skills themselves after editing them: `python3 tools/check_skills.py` (front matter, names, links, the
paths they cite, and the `.claude/skills` links).

Do not open windows or take screenshots on the user's screen; check visuals from offscreen renders.

## Code Search and Context Efficiency

Use XERJ as the preferred discovery tool when it is available and its index is current.

- Search before reading. Locate relevant files, symbols, implementations, and documentation through indexed queries instead of loading large files or directory trees into context.
- Retrieve only the relevant passages initially. Expand to surrounding code and related files when needed to understand behavior.
- Treat search results as navigation aids, not authoritative evidence. Verify important claims against the actual source code, especially execution paths, configuration, defaults, and version-specific behavior.
- Use direct file reads, `rg`, or other repository tools when exact text matching, exhaustive search, or inspection of recent unindexed changes is required.
- Never assume that an indexed result reflects the current checkout. Verify the index's freshness before relying on it.
- Do not repeatedly reindex unchanged repositories. Reuse existing indexes when possible.
- If XERJ is unavailable, unconfigured, stale, or unsuitable for a task, fall back to ordinary repository search without blocking the work.
- Optimize total task cost and correctness, not search-tool usage or token count alone.

For detailed XERJ setup and query workflows, consult the project's code-search instructions when needed.
