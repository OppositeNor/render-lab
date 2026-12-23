---
name: packages
description: Create, change, build, and troubleshoot Render Lab packages, the self-contained folders the lab loads at run time (sources in packages/, built beside the binary). Covers the manifest (import, optional imports, export, optional dependencies, library, negotiate, provides, series, fields, notices, description), resource collections (TOML or Lamlet), kinds, full keys and references, overrides, built tool outputs, demos, a package's cdylib and its negotiation (`lab::negotiate!`), local packages with a Cargo workspace of their own, packing, the cook step, package statuses and the Packages page, and the loader's errors. Use when adding or editing a manifest.toml or a collection, adding a resource, scene, shader module, text table, or demo entry, giving a package code, when a package or its library does not load, or when asked how packages, the loader, or the negotiation work. For an investigation's code inside its library use `new-investigation`; for live scripts use `render-lab-lamlet`.
---

# Packages

Everything the lab shows comes from **packages**: folders, each with a `manifest.toml`. The binary (`src/main.rs`)
only runs the lab (`lab/`, a Rust dylib). The **loader reads only the built packages**, the folders of `packages/`
beside the binary (`target/release/packages/<name>/`): it mounts each package's resources and opens each package's
library to get its investigations. The **source packages** are the folders of the checkout's `packages/`; every
launch from a checkout first builds them into the binary's `packages/` (`lab/src/cook.rs`), incrementally, so an edit
shows on the next launch. The formats are documented in the code: the manifest in
`lab/src/packages.rs`, a collection in `lab/src/pipeline/mod.rs`, the negotiation in `lab/src/plugin.rs`. Read them
before changing a format; this skill is how to use them.

## 1. A package is self-contained

Everything a package is lives in its directory, so it can be packed and shared. A source package:

```
packages/<name>/
  manifest.toml        what the package is: its metadata, imports, exports, library, and what it provides
  resources.toml ...   its collections: [[resource]] and [[shader]] tables (any file names; the manifest lists them)
  text/, shaders/, demos/, params.toml, pseudocode/, source-index.json, assets/ ...   its content
  knowledge.toml       its chapters' requirements in the knowledge graph and its audience (resource id `knowledge`; the knowledge-graph skill)
  shading.toml         its frame, if it shades the scene its own way (resource id `shading`; lab/src/shading_file.rs, the render-graph skill)
  video/               a narrated video's inputs (video.json, storyboards, diagrams), for tools/video
  Cargo.toml, build.rs, src/   its code, if it has investigations (section 5)
  build/               what its tools write (git-ignored)
```

Its narrated videos are a package of their own, `packages/<name>_narration/`: no code, its demos (`for =
"<name>"`, section 2) and the `built` timelines and narration tools/video writes into its `build/timelines/<lang>/`
and `build/video/<lang>/` from `packages/<name>/video/`. The CI's release leaves it out of its platform archives;
`tools/publish_narration.py` builds, checks, and uploads it beside them, the same on every platform. The
investigation's manifest names it as an optional `[[dependency]]` with its release `url` (`{version}`: the lab's),
and its library does without it (`optional ["<name>_narration"]`, section 5); the homepage (the selection page and
the Packages page) then offers to download it when it is missing: the user confirms the address
(`lab/src/download.rs`, the lab's only network access, through `curl`), and the archive is unpacked safely
(`lab/src/archive.rs`) and installed only if it is that package's narration package and nothing more: no code, no
shaders, no overrides (`packages::check_narration`, `lab/src/install.rs`).

Its built package, which the build writes and the loader reads (never edit it; it is rebuilt from the source):

```
target/release/packages/<name>/
  manifest.toml        the source's, with one collection, and `cooked-from` (the source package it was built from)
  resources.toml       every resource: `file` (its output), `source` (for messages), `stamp`; and the shaders
  text/, shaders/, build/timelines/ ...   `file` and `directory` resources, at their paths in the package (hard links)
  cooked/<key>.bin     processed resources (radiance, mesh)
  lib/lib<name>.so     its library, linked from where Cargo put it (beside the binary)
```

`render_lab` is the lab's own package (the sky, the teapot, the scenes, fonts, the lab's WGSL and text); every investigation's
package imports it. `packages/o3de_lighting` is the full example of an investigation's package.

## 2. The manifest

```toml
id = "my_feature"                    # the directory name and stable ID: lower-case words joined by `_`
name = "My Feature"                  # shown above the ID on the Packages page
author = "Your Name"
contact = "you@example.com"          # optional
license = "MIT"                      # the package's own content; each resource also names its source's license
export = ["scene/garden"]            # its own keys other packages may name (a list, may be empty)
library = "my_feature"               # optional, with `negotiate`: its code (section 5)
negotiate = "my_feature_negotiate"
credit-text = "notice-credit"        # optional: a short copyright and license line, after the engine's version at the top right
requires = ["ray-tracing"]           # optional: what its investigations need of the lab (lab/src/packages.rs `REQUIREMENTS`)
field = "render_lab.computer-graphics"   # optional: the field of study (homepage folder) its investigations are in
description-text = "package-description" # optional: a key of its text tables, a line on what it holds (the Packages page)

[import]                             # after the top-level keys, before the first table
required = ["render_lab"]            # the packages whose resources it names (a list, may be empty)
optional = ["other_feature"]         # optional: packages it uses when they are installed (below)

[[dependency]]                       # optional: a package it can use when it is installed (below)
name = "my_feature_narration"
url = "https://…/v{version}/my_feature_narration-v{version}.zip"   # optional: where it is published (https)

[[provides]]
type = "resource"                    # a collection, relative to the manifest (names inside the package joined by single `/`s: no `.`, `..`, or `//`)
path = "resources.toml"

[[provides]]
type = "demo"                        # a narrated timeline the homepage's Watch plays (a narration package's)
key = "video"                        # letters, digits, `-`, `_`; unique in the package
title = "How My Feature Works"         # the edition picker names it by its timeline's language (locales.toml)
timeline = "timeline/en"             # resources (keys of this package, or `<package>.<key>`)
audio = "narration/en"
for = "my_feature"                   # optional: the imported package whose investigations it narrates (else its own)

[[provides]]
type = "series"                      # investigations told one after another as the parts of one story
key = "indirect-lighting"            # letters, digits, `-`, `_`; unique in the package
title = { en = "Indirect lighting in Godot", zh-CN = "Godot 中的间接光照" }   # by language, `en` required
summary = { en = "Three parts, from the simplest to the most involved: …" }
parts = ["godot_ssr", "godot_sdfgi", "godot_voxelgi"]   # in order; each a package `[import]` requires

[[provides]]
type = "field"                       # a field of study: a folder on the homepage's fields page
key = "computer-graphics"            # letters, digits, `-`, `_`; unique in the package; exported for others to join
title-text = "field-computer_graphics"            # its name: a key of its text tables (both languages)
summary-text = "field-computer_graphics_summary"  # optional: a line about it, the folder's hover hint
icon = "icon/field-computer-graphics"  # a PNG resource (a white mask, tinted where drawn; tools/icons/)
order = 0                            # optional: place on the page, smaller first; ties keep the packages' order

[[notice]]                           # optional: a legal notice of what the package holds
notice-text = "notice-copyright"     # a key of its text tables (both languages)
license = "LICENSE-Engine.txt"       # optional: the file of its terms, in the package; built with it
```

Use the ID for imports, dependency `name` fields, resource prefixes, series parts, demo `for` and `--package`.
Older manifests without `id` use `name` as both ID and label. In `packages --json`, look up packages by `id`.

`requires` names what the package's investigations cannot run without. The lab knows one requirement,
`"ray-tracing"`: hardware ray queries (Vulkan; lab/src/gpu.rs), which the lab turns on where the GPU has them
(`RENDER_LAB_RAY_TRACING=off` turns them off). Where a requirement is not met, the loader (and `--list`)
list the package's investigations as unavailable, with the reason, and `--package` refuses with it; the
package's shaders still validate in its build (the lab validates with the ray-query capability).

- Unknown keys are errors. `library` and `negotiate` come together or not at all.
- Packages load after the packages they import (then by name); the homepage lists investigations in that order.
  Each package gets a status (`packages::scan`, lab/src/packages/dependencies.rs): a manifest that does not read is
  **refused** (named by its directory); a package whose import is not installed, waits, or was refused, that imports
  itself, or that is part of an import cycle **waits**, with the reason; a package whose demo or field reference does
  not resolve is refused. The rest are **active**, and the rest still load either way. Only active packages are
  mounted; cook builds a waiting source package as its manifest alone, with `waits-on` naming what it missed, so it
  keeps waiting where those packages are installed beside it until it is cooked again. The cook's scan also counts the
  packages installed beside the build that it did not build (a downloaded one): they decide what is available, and
  it neither builds nor removes them. A cyclic component (through
  imports and installed optional imports) waits whole. `render-lab packages` and the homepage's
  Packages page list every package with its status.
- A **`[[dependency]]`** names a package it can use when it is installed (its `name`, and its `url` if published:
  `https`, `{version}` the lab's version). Unlike an import, it orders nothing and gives no access to keys, so a
  dependency may import its dependent (a narration package imports its investigation). It is available when it is
  installed and its manifest reads. A package without a library waits until all are; one with a library decides in
  its negotiation (section 5). It may not also be an import, or the package itself.
- An **optional import** (`[import]`'s `optional`) is a package it uses when it is installed: installed, it orders the package as an import
  does (a cycle through it waits); it is **available** when it is active. Then the package's content may name its
  exported keys, from a Lamlet collection's `some` branch (section 3), and its library is handed the optional
  import's library (`optional imports [..]`, section 5). Unavailable (not installed, waiting, refused, or its library
  not active), it is a missing name in the negotiation, and the package still loads. It may not also be an import or
  a dependency, or the package itself; its Lamlet binding starts with a letter (not `9q`), is no name `Import* std`
  brings in (`std`, `map`), Lamlet's literals (`true`, `false`), or the imports package's (`key`), and no two may make the same one (`a1`, `a_1`).
- `description-text` is a key of the package's own text tables (both languages), shown on the Packages page. Without
  one, a series package shows its first series' summary and a narration package a line of the lab's.
- Every `export` must name a resource, shader, or field the package declares.
- A **field** groups investigations by field of study (lab/src/packages/fields.rs). Play opens the fields page, a
  folder per field that has an investigation that can run (its icon, name, and number of investigations); a folder
  opens the selection page of its field's engines. A package joins one with `field = "<package>.<key>"` (a package it
  imports, which exports the key, or its own); one that joins none goes to the Other folder, and
  `render-lab packages` says so. `render_lab` declares `computer-graphics`; a field of another subject is declared by
  its utility package, so the lab holds no list of fields.
- A **series** orders investigations as the parts of one story (`packages/godot_indirect`, a package with a manifest
  only). Each part is a package with an investigation and its own chapters (numbered from 1) and narrated timelines.
  The homepage's Feature column lists the series as a folder (its title and `›`, "A story in n parts") in place of its
  parts; choosing it opens it, the column then listing its parts in order under a row that closes it (as does Esc),
  and the detail panel shows "Part n of m"; each part is watched on its own (a timeline pauses on its last frame). The video builder writes `part` into each part's timeline, and its chapter tag reads `PART 1 / 3   01 / 08`.
  `render-lab series` lists the series and checks that a part's audience (knowledge.toml `known`) knows what the
  parts before it teach.
- A package that holds an engine's code, or names it, gives its **notices**: the copyright and license of code ported
  from it (the license's own requirement, e.g. MIT's notice in every copy of a substantial portion) and the engine's
  trademarks, with no claim of affiliation. The lab shows them on the homepage's selection page and on a card that ends
  every video of the package, and the video builder writes them, with each license's full text, to `NOTICE.txt`
  beside the video.
- Notice and credit texts write symbols as their characters (©, ®, ™); `{ $year }` in a credit is the current
  year.

## 3. Collections and keys

A collection is a list of `[[resource]]` and `[[shader]]` tables:

```toml
[[resource]]
id = "scene/garden"                  # its key: lower-case words joined by `-`, in groups joined by `/`
kind = "file"                        # its processor: file, radiance, or mesh (lab/src/pipeline/mod.rs, KINDS)
source = "scenes/garden.toml"        # relative to the collection
license = "MIT"                      # the source's license, as THIRD_PARTY.md records it

[[resource]]
id = "teapot"
kind = "mesh"                        # every parameter its kind takes, no defaults:
source = "assets/models/teapot.obj"  #   mesh: scale, leaf-triangles, max-depth
license = "…"                        #   radiance: sun-cap, levels
scale = 0.14
leaf-triangles = 4
max-depth = 30

[[shader]]
id = "shader/my-shading"             # a WGSL module, composed at run time from its parts, in order
parts = ["render_lab.shader/scene", "wgsl/my-shading"]
```

- **Keys and full keys.** A key belongs to its package; everywhere else a resource is named by its full key,
  `<package>.<key>` (`render_lab.font/dejavu-sans`). The lab's and an investigation's Rust code always name full keys:
  `lab::resources::get("my_feature.scene/garden")`.
- **References** in a package's content (shader `parts`, `override`, a demo's `timeline` and `audio`, a
  demonstration's `scene` and the presets it `include`s): a plain key is the package's own (a preset by its name,
  `"wide-camera"`); `<package>.<key>` must name a package in `[import]` and a
  key that package exports (`render_lab.demo-preset/room-camera`, the study room's overview camera several
  investigations share). Anything else is an error that names the manifest and the rule.
- **Kinds.** `file` is the source's bytes as they are; `directory` is a folder of files read where they are (the
  diagram frames a timeline names beside it). Both are linked into the built package at their paths. `radiance` makes
  an HDRI into the environment's levels, and `mesh` makes an OBJ into a BVH, at `cooked/<key>.bin`. The build remakes
  an output only when its stamp changes (its kind, processor code, parameters, and its source's size and time). A new
  kind is a processor in `lab/src/pipeline/`. A source must be inside its package.
- **Lamlet collections.** A `[[provides]]` collection may be a `.lam` file whose static binding `collection` is the
  record a TOML collection is (`{. resource {' …} shader {' …}}`, each entry a record of the same fields;
  lab/src/pipeline/lamlet.rs). It imports `render_lab_imports`, which the lab writes from the package's
  optional imports: each is a binding in camel case (`other_feature` is `otherFeature`) of type `Option Imported`,
  `some` while it is available, and `{key p "wgsl/x"}` is `p`'s full key. So the type check makes the collection name
  an optional import's keys only where it has it:

  ```text
  $[Import* std]
  $[Import* render_lab_imports]

  $[# _own [% {' {. id "wgsl/ao" kind "file" source "wgsl/ao.wgsl" license "MIT"}}]]
  $[# {_compare v} {' {. id "shader/compare" parts {' {key v "wgsl/cone-trace"} "wgsl/ao"}}}]
  $[# collection [% {. resource _own shader {caseOption otherFeature {^ {} {'}} _compare}}]]
  ```

  The cook evaluates it for every choice of the optional imports the checkout has (each `some` or `none`, at most 8
  of them), each choice's references resolved with that choice's optional imports (a `none` branch may not name the
  import's keys), and builds what any choice lists (marked `conditional` in the built collection, a copy of the `.lam`
  it evaluated kept in the built package's `collections/`, where no resource may be built); an id must name the same
  resource in every choice; and in every choice (with the package's TOML collections) each export, each own key a
  demo or a field's icon names, and each own part of a shader must be declared. The built manifest's
  `cooked-without` lists the optional imports the checkout lacked, which stay unavailable to the package until it is
  cooked again, so the loader, evaluating it again with the packages it found, only selects what was built. Only a
  Lamlet collection names an optional import's keys; a TOML collection's references may not. The build's shader check
  skips it, any shader with a part only it could declare, and every shader of its package that composes another
  package's resource (it may override it); the run time validates them as it composes them.
- **Overrides.** A resource marked `overridable = true` (and exported) may be replaced, for everyone, by a resource of
  a package that imports it: `override = "<package>.<key>"`. Two packages may not override the same key.
- **Tool outputs.** `built = true` marks a file (or directory) a tool writes into the source package
  (`source = "build/timelines/en/timeline.json"`). It may be missing until the tool runs; the next launch builds it
  into the built package, and `render-lab resources` shows `not built` until then. A narration package's demos name
  such resources: tools/video writes them.
- **Experiments.** An experiment file (`lab/src/experiment.rs`) declared as `experiment/<name>`
  (`kind = "file"`, `source = "experiments/<name>.toml"`) is offered by the viewer's Experiments tab and run by
  `render-lab experiment <package>.experiment/<name>` (the `experiments` skill).
- **Quizzes.** A quiz file (`lab/src/quiz.rs`, its format in the module's comment) declared as `quiz/<name>`
  (`kind = "file"`, `source = "quiz/<name>.toml"`) gives the homepage's part its Quiz button and the viewer its Quiz
  tab; its text is the package's keys, in `-text` fields (the `new-story` skill, "The quiz").
- **Text.** A package's on-screen text is a Project Fluent file per language that render_lab's `locales.toml` registers
  (`text/en.ftl`, `text/zh-CN.ftl`), declared as `text/<code in lower case>` (`text/en`, `text/zh-cn`), read by the code
  with `tr("key")`, which `lab::text_table!("<package>.text")` defines in its text module. A complete language's table
  has every key; a draft one's may miss keys, which show in its fallback languages (`render-lab i18n` lists them). Data
  files name text keys in fields ending in `-text` (`title-text = "scene-garden"`), and pseudo-code listings in their
  `# title-text:` and `# dispatch-text:` headers.

## 4. Content without code

A package with no `library` is content only: scenes, shaders another package overrides, sounds, or a shared replay
(its demos' timelines and audio, with what they show). Its resources mount, its demos are listed for the
investigation whose package they belong to, and it needs no build. Check it with `render-lab packages` and
`render-lab resources`.

## 5. A package with code

An investigation's code is a library in its package, a **cdylib** the lab opens at run time.

`Cargo.toml` (copy `packages/o3de_lighting/Cargo.toml`):

- `[lib] crate-type = ["cdylib"]`.
- Depend on `lab = { package = "render-lab-core", path = "../../lab" }`, and otherwise **only on crates the lab
  depends on, with the lab's exact versions and no more features** (copy the lines from `lab/Cargo.toml`). The binary,
  the lab, and every library must share one build of the lab; a new dependency, or a new feature of one, splits it.
- `[build-dependencies] render-lab-check = { path = "../../lab/check" }`, and a `build.rs` that calls
  `render_lab_check::check_package(&dir, &dir.join("src"))`: the package's shaders validate with naga, and its text
  tables match the keys its code and data name. Copy `packages/o3de_lighting/build.rs`.

`src/lib.rs` (copy `packages/o3de_lighting/src/lib.rs`):

```rust
mod my_engine;

use lab::investigation::Investigation;
use lab::plugin::InvestigationsFn;

fn investigations() -> &'static [&'static dyn Investigation] {
    static ALL: [&dyn Investigation; 1] = [&my_engine::feature::FEATURE];
    &ALL
}

lab::negotiate!(my_feature_negotiate, ["investigations" => investigations as InvestigationsFn]);
```

- The symbol is the manifest's `negotiate`; the library's file is `lib<library>.so`.
- The investigation's `fn package(&self) -> Option<&'static str> { Some("my_feature") }` ties it to its package: its
  timelines are the demos of its narration package (`for` it), and its text, listings, demonstrations, and shading
  name its keys.
- The library names the lab's items as `lab::…`. A lab item the library uses must be `pub` (not `pub(crate)`), and a
  lab macro `#[macro_export]`.
- Add a public package to the root `Cargo.toml`'s `[workspace] members` and `default-members`, so
  `cargo build --release --locked --offline` builds it.
- **A tab of the viewer's dock** is a feature (`lab/src/feature/mod.rs`): a `Feature` (its id, its tab's label, or
  none for a feature without a tab, its order, whom it is `available` to, its `layout`, the story panels it draws,
  its homepage button, its snapshot pages with their `--page` help) and its `FeatureModel` and `FeatureView`.
  The model holds choices such as a quiz answer. The view keeps transient UI state and sends a typed
  `FeatureMsg` through the viewer's update. It draws its dock, panels and overlays and handles snapshot
  steps. Features without durable choices can use the default empty model. Every tab and panel
  of the lab is a feature (`lab/src/feature/`: Parameters, Experiments, Code, Sources, Prerequisites, Frame graph,
  Quiz, Captions, and the tab-less Performance): copy the nearest. A package adds its own with the optional
  `features` handle, `"features" => features as lab::plugin::FeaturesFn` (`fn() -> &'static [&'static dyn Feature]`)
  beside `investigations`; its label is its own text (`lab::i18n::package_text`), and `available` usually checks
  `investigation.package()`. An id another feature has is left out, and the loader says so. Nothing else in the lab
  changes for a new tab: no enum, action, field, or snapshot arm.
- **Behaviour can be content instead of code:** a `script/<name>` resource (Lamlet), with what is heavy exposed by
  `Investigation::script_natives` (`render-lab-lamlet`, section 6).

### The negotiation, in short

The loader opens the libraries in the packages' order (imports first, `packages::load_all`), fills a C structure,
`Negotiation` (its size, its interface version, its lab build's fingerprint, a map, and the handles of its imports'
libraries), and calls the function. `lab::negotiate!` expands in the library: it checks the size, the
version, and that the fingerprint is the one the library was compiled against (`lab::plugin::ABI`: the lab's version,
the compiler, a hash of its sources, its derive macros', render_lab's code (`lab::utility`), and the versions its
dependencies resolved to in the building workspace's `Cargo.lock`), resolves its C imports (below), and only then
hands it the names of its unavailable `[[dependency]]` packages and optional imports with a flag for each (the
loader's memory): it flags each it cannot do without (all but those `optional [..]` names:
`lab::negotiate!(sym, [handles], imports [..], optional imports [..], optional ["my_feature_narration"])`, each
list may be left out, in that order) and answers `WAIT` without registering a handle;
otherwise it registers each handle in the map through the loader's `register`. The loader refuses `WAIT` with no
flag set and `NEGOTIATED` with one set. A package whose library waits keeps its content mounted, its investigations
left out; `render-lab packages` says what it waits for. A package whose imported library was refused is refused too,
with the chain, and one whose imported library waits waits on it. A library built against
another lab refuses before it runs any lab code; the loader never unloads a library. Handles are looked up by name
(`Handles::investigations`, `Handles::features`; a library without one has none); a new kind of handle is a new name and type in `lab/src/plugin.rs`, both sides.

### Code another package uses: a C interface

Rust has no stable ABI, so code one package's library shares with another's crosses as C functions
(`lab/src/plugin/abi.rs`; the pilot: `packages/godot_voxelgi/interface` and `src/exports.rs`, imported by
`godot_sdfgi`). Code that is engine-neutral and used by several packages belongs in `lab::utility` instead
(`packages/render_lab/src`: `parallel::par_map`, `program::dispatch`, `selftest::Report::write`); an interface is
for code that is one package's and that another uses.

- **The exporter** keeps the code, and an `interface/` crate beside its `src/` (a workspace member, depending on the
  lab and its crates only) with the `repr(C)` types (`lab::c_struct!`: integers, `f32`, fixed arrays, structs of
  them; no glam types), each function's type, and an `Import` static per function. Its library writes the functions
  with `lab::export!`: `pub fn <package>_<name>_v<major>(…) -> Result<(), String>` becomes an `extern "C"` symbol
  that takes the caller's `*mut RlBuffer` last, returns an `RlStatus`, runs its body under `catch_unwind`, and has a
  `<symbol>_signature` beside it (a fingerprint of its parameters' names, sizes, and alignments). A breaking change
  is a new major; adding a function adds a symbol. The caller owns every buffer.
- **The importer** imports the package in its manifest, depends on the interface crate (`path =
  "../<exporter>/interface"`, never on the exporter's own crate), and names the statics in its negotiation:
  `lab::negotiate!(sym, [handles], imports [iface::LTC_DIFFUSE, …])`. They are resolved before any handle is
  registered; a missing symbol or another signature refuses the package at load. `render-lab packages` lists what
  each library `resolved`.
- **An optional importer** lists the package in `[import]`'s `optional` and names the statics under `optional imports
  [iface::CONE_TRACE, …]`: each is resolved when the loader hands that package's library and stays empty otherwise.
  It calls one through `Import::try_get()`, an `Option` of the function (`get()` is for required imports), and names
  the package in `optional [..]` to load without it.
- `lab/abi-test/` holds a test exporter and importer the lab's tests load (`src/packages/library_tests.rs`).

## 6. A local package

A package that must not be published (its engine's license does not allow it) is a package like any other, with
three differences:

- Its directory is ignored, and its code is a Cargo workspace of its own, as AGENTS.md's rules say. Seed its lock with a copy of the root `Cargo.lock`, and copy the root's
  `[profile.release]`.
- It links the lab through a symlink in its directory, `lab -> ../../lab`, and depends on `path = "lab"` (and
  `lab/check`). The lab's path from its workspace's root is then the same as from the repository's, so Cargo builds
  the same lab with the same symbols.

Build it **after** the repository's workspace, every time the lab changes:

```sh
cargo build --release --locked --offline                                              # the binary, the lab, the public packages
cargo build --release --locked --offline --manifest-path packages/<name>/Cargo.toml   # the local package
```

Each of the two recompiles the lab once (Cargo's freshness check includes the path it was built through), with the
same symbols; that is expected. A local package's tests run with `cargo test … --manifest-path packages/<name>/Cargo.toml`.

## 7. Packing a package to share it

A built package is the packed form: copy its folder (`target/release/packages/<name>/`, following its hard links,
`cp -rL`) and drop it into the receiver's `packages/` beside their binary. It is self-contained: its manifest, its
built resources, and its library. A built package that did not come from the receiver's checkout (its `cooked-from`
is not theirs) is read as it is and never rebuilt or removed by their build; one with the name of a source package of
theirs is an error, so rename one of them.

- A content-only package (a shared replay: its demos' timeline, audio, and frames, with the scenes they show) needs
  nothing else.
- A package with code carries its library in `lib/`. It loads only into the identical lab build (the fingerprint), so
  between different builds share the source package instead, and let the receiver build it.

## 8. Commands and errors

`render-lab packages` (each package's metadata, imports, optional imports, exports, dependencies, library and its handles and resolved
imports, demos, series, fields; then the waiting packages with what they miss, and the refused ones with the error;
`--json` gives each a `status`), `series`, `resources`, and `cook` report them (AGENTS.md, Validation). `RENDER_LAB_ROOT` (or `--root`) names the source checkout whose packages are built (by default the one the lab was
built from; a binary without one only reads what is beside it). `RENDER_LAB_PACKAGES` is the built packages' folder,
instead of `packages/` beside the binary. `RENDER_LAB_ONLY_PACKAGES` (names, comma-separated) makes the lab see only
those packages: the others, sources and built, are not scanned, built, or removed (`tools/frame_identity.py` gives
both builds the same packages with it).

| Message | Meaning |
|---|---|
| `` waits: `x` is not installed `` | the package waits for an import (or, without a library, a dependency): install `x`, or fix `[import]` |
| `` waits: `x` waits `` / `` `x` was refused `` | the import waits or was refused itself: fix that one first |
| `` waits: `b` closes an import cycle: a -> b -> a `` | packages import each other, directly or not: the path |
| `` library waits: `x` is not available, and its library needs it `` | a missing dependency its `negotiate!` does not name `optional` |
| `it negotiated, and flagged a dependency …` / `it waits, and flagged no dependency …` | the library's answer contradicts its flags: a hand-written negotiation, fix it |
| `imports `x`, whose library was not loaded: …` | the imported package's library was refused (the reason follows): fix that one |
| `it could not resolve an import: … exports no …` / `… has another signature` | the exporter lacks the symbol, or its interface changed: rebuild both against the same interface crate |
| `` `p.k`: the package `p` does not export `k` `` | add `k` to `p`'s `export`, or name another key |
| `` names the package `p`, which `[import]` does not list `` | add `p` to `[import]`'s `required`; `optional` only for a reference in a Lamlet collection's `some` branch (a TOML collection, demo, or field may not name an optional import's keys) |
| `` names the optional import `p`, which is not available `` | a key of an optional import outside a Lamlet collection's `some` branch |
| `` names the optional import `p`: only a Lamlet collection names its keys `` | a TOML collection, demo, or field names an optional import's key: move it into a `.lam` collection |
| `` `…` names another resource when the optional imports differ `` | a Lamlet collection gives one id two resources: give each its own id |
| `` exports `…` `` / `` demo `…` names `…` as a resource `` / `` field `…`'s icon is `…`, a resource `` / `` shader `…` composes `…` ``, `which it does not declare with every choice of its optional imports` | declare it in every branch of the Lamlet collection (or a TOML one), a demo's timeline and audio and a field's icon as resources (not shaders); for an export, or stop exporting it |
| `` `…` is built at …, where the built package keeps its Lamlet collection `` / `` the notice license … is where the built package keeps its Lamlet collection `` | a `file` resource's source or a notice's license is under `collections/`: move it |
| `` waits: `x` could not be used when it was built `` | a manifest-only build (its source waited at cook time): cook it again with `x` usable |
| `` `…` was not built (the package was cooked without an optional import it needs …) `` | cook the package again with that package installed |
| `exports `k`, which it does not declare` | a typo in `export`, or a missing resource |
| `` overrides `…`, which is not `overridable` `` / `is overridden by … and …` | the override rules (section 3) |
| `library …: not built` | build the workspace (or the local package, section 6); the next launch links it in |
| `… was not built from … (it came from elsewhere)` | a shared built package has a source package's name: rename one |
| `packages: no …/packages` | no built packages beside the binary and no checkout to build them from |
| `library …: … undefined symbol …` | the library was built against an older lab: rebuild it |
| `negotiation …: it was built against another build of the lab` | the lab changed since: rebuild the library |
| `no negotiation function `…`` | the manifest's `negotiate` does not match `lab::negotiate!`'s symbol |
| `no investigation is installed` | no library loaded: read the messages above it |

A package whose library fails or waits is reported and its investigations are left out; its content still mounts.
A package that waits at the dependency check (or is refused) mounts nothing; the other packages load.

## 9. Checks after changing a package

Every change:

1. The build with no warnings (each local package's workspace after it, section 6); its `build.rs` has checked its
   shaders and text.
2. `render-lab packages` (the package is listed, its library loaded with its handles) and `render-lab resources` (each
   new resource built, not `not built` unless a tool has yet to write it).

Then what the change touches:

- Content an investigation shows (a scene, a demonstration, a shader, text): the investigation's selftest and an
  offscreen snapshot of it, looked at; a demo entry, its timeline in the homepage autotest.
- A format or the loader (`lab/src/packages.rs`, `lab/src/pipeline/`, `lab/src/cook.rs`, `lab/src/plugin.rs`): the
  unit tests (`cargo test --release --locked --offline --workspace`), the homepage autotest, every investigation's
  selftest, and the frame identity check (AGENTS.md, Validation).
- Anything in `lab/` or `packages/render_lab`: the frame identity check, and every local package's workspace rebuilt.
- A public package's files, or anything near the public/local boundary: the public build (AGENTS.md, Validation).
