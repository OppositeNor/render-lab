# Using Render Lab

[Render Lab](../README.md) · [Build](../BUILD.md) · [简体中文](usage.zh-CN.md)

## Homepage and settings

Started without a command, `render-lab` shows a loading page while the scene behind its title screen loads, then the
**title screen**, like a game's, behind frosted glass, with **Play**, **Config**, **Packages** (each installed package, its
status, and what it misses), and **Quit**, a globe with the language
in the top-right corner (it opens Config at the Language option), and the copyright, license, and version in the
bottom-left corner. A photosensitivity warning covers it first, in the configured language, until **Continue**, and
again, in the new language, whenever a saved setting changes the language.

- **Packages** lists packages on the left, with refused and waiting packages first. The gray ID under a display name
  is the value to use with `--package`. A green dot means active, orange means active with optional packages or a tool runtime
  unavailable, and red means waiting or refused. Select a package to see its status, author, license and any description,
  missing dependencies or narration downloads on the right. If the manifest cannot be read, the panel shows the
  directory ID, refusal status and error.
- **Play** opens the selection page: the engines and features of the installed investigations. Each feature can be
  watched as its narrated video, explored in its demonstrations, experimented with, and, when its package has one,
  taken as a quiz (**Take the quiz**): multiple-choice questions on its story, each at the right of a live view of the
  demonstration it asks about, which can be turned, clicked, and changed to find the answer; the score at the end.
- **Config** edits the settings in `~/.config/render-lab/config.toml`. An absolute `$XDG_CONFIG_HOME` is used instead
  when it is set (a relative one is ignored); on Windows, `%APPDATA%\render-lab\config.toml` is the fallback. A tab
  per category:
  - **Interface**: the **Language** (English or 中文: the homepage's text, and the narrated edition the selection page
    offers first, English when a feature has none in it; the demonstrations follow it too) and the **Theme**, the colours
    of the homepage and the viewer (below).
  - **Render**: **Full Screen**.
  - **Audio**: the volumes of the **Music** and the **Narration**, each a slider with a mute button that keeps its
    level. The viewer's timeline bar also sets the narration's volume; the viewer keeps it in the file when it
    closes.

  **Save and Apply** applies the Interface and Audio settings and writes the file at once. A change to the Render
  settings is tried behind a ten-second countdown instead: **Apply** keeps it and writes the file, while **Restore**,
  Esc, or letting the time run out puts the previous one back. Nothing is written before Save and Apply. With nothing to
  save, the first button is **Return**; a tab with edits has a dot, and an option that differs from its default is
  marked, with a **Restore** for that option alone; **Discard** drops the edits, and **Restore Defaults** shows the
  defaults.
- **Themes** are TOML files, one per theme, named by their file's stem (`theme = "tokyo-night"` in the settings).
  The lab reads them at run time from `themes/` beside the binary, where the build puts the ones it offers (from
  [`themes/`](../themes): **One Dark Pro**, **Tokyo Night**, and **VS Code**), and from the settings folder's
  `themes/` (`~/.config/render-lab/themes/`; `%APPDATA%\render-lab\themes\` on Windows), whose files take the place of
  the binary's of the same name. The folder follows the settings file's precedence: an absolute `$XDG_CONFIG_HOME` is
  used instead, then `%APPDATA%` on Windows. A theme names itself and
  sets every colour of the interface; [`themes/one-dark-pro.toml`](../themes/one-dark-pro.toml) describes each key. The
  lab's own colours are the built-in theme **Render Lab**, the default, which recordings always use, so a recorded frame never depends
  on the settings.
- **Every slider, checkbox, and choice** has a **?** after its name: hovering it says what the value does, in the
  interface's language.
- **The viewer's windows**: the header holds what acts on the viewer (the demonstrations, Play, Step, Reset, the
  timeline, the **Windows** menu, Home), and the footer the timeline bar; everything else is in a window, each with
  the same title bar. **Controls** has the tabs (Sliders, Experiments, Code, Sources, …) with **Reset parameters** and
  **Free camera** at their end, and the shown tab's values; **Data** (the panel) shows the frame's record, readout,
  listing, or graph; **Scene** lists what the scene holds (below). A window is docked to the left, the right, or the
  bottom, the viewport taking the rest, or floats over the viewport: drag its title bar to move it, and drop it near
  an edge to dock it there (the edge lights up first); drag a docked window's inner edge, or a floating one's corner,
  to resize it; the chevron collapses it to its title bar, and double-clicking the title bar puts it back in its
  place. The **Windows** menu shows or hides each one, and its **Reset layout** puts them all back, as Config's
  **Restore Defaults** does. Where each window is gets written to the settings file as each change ends, so the
  viewer opens with it next time. Recordings always use the fixed layout.
- **The camera** in the viewport: drag to orbit, **Shift**-drag (or the middle button) to pan, the wheel to zoom.
  Holding the **right button** flies: the pointer turns the view about the eye, **W A S D** move along it, **Q** and
  **E** down and up the world's vertical, **Shift** faster, and the wheel sets the speed while flying.
- **The Scene window** lists the scene's objects and the lights and points the demonstration places. Selecting one
  puts a gizmo on it in the viewport and its values below the list: **Move** drags it along an arrow or in a square's
  plane, **Rotate** turns it about the vertical with the ring, **Scale** sizes it with the handle, and the sliders
  set the same values exactly (as do timelines and stories: `object.teapot.x`, `object.teapot.yaw`, …). **Focus**
  (**F**) turns the camera to it; **Reset** puts it back. An investigation that draws the scene from data it baked keeps its
  objects fixed, and the walls and the floor always stay.
- **F11** saves a screenshot of the window (the homepage or the viewer) to `build/screenshots/`.

## Commands

Run these commands from the repository root:

```bash
cargo run --release                                   # the homepage
cargo run --release -- --list                         # the packages that hold investigations (the values --package takes)
cargo run --release -- home --snapshot home.png       # the title screen rendered offscreen (--page select, config, packages, title-card, starting, viewer, viewer-timeline, viewer-experiments, viewer-compare, or viewer-quiz for the others)
cargo run --release -- home --autotest home.json      # click through the homepage offscreen (it uses its own settings file)
```

The lab also has `render` (record a timeline into FFmpeg), `selftest`, `layout`, and `viewer-autotest`, and every
command takes `--package PACKAGE` (default: the first one listed):

```bash
cargo run --release -- --package o3de_lighting selftest --report o3de.json   # the port against its CPU mirror, frames, sources
```

`graph --json` prints the frame graph, `pass-source <node>` prints a pass's WGSL as text, and
`performance --json [--demo <key>]` measures GPU time per pass in an offscreen session.

## MCP

The optional [MCP package](../packages/mcp/manifest.toml) uses system Python 3.10 or later
in the Python 3 series and the standard library. Run `render-lab tools` to check availability.
Open **Packages → Render Lab MCP → Set up MCP**, click **Copy prompt**, and paste it into
your agent on the same machine. The prompt asks the agent to install the server and includes
the executable path and arguments. The agent chooses how to configure its client.

On Linux the Copy button uses `wl-copy`, `xclip` or `xsel`. The preview stays visible if copying fails.
The preview uses the running binary's absolute path. Update the client configuration if you move it.
For manual setup, the launch entry looks like this.

```json
{"command": "/absolute/path/to/render-lab", "args": ["tool", "mcp.mcp"]}
```

The first `mcp` is the package ID and the second is its tool key. For Claude Code, register it
from your terminal with the absolute path to your build.

```sh
claude mcp add render-lab -- /absolute/path/to/render-lab tool mcp.mcp
```

From a checkout you can also run `python3 packages/mcp/tools/mcp.py --root /path/to/render-lab`.
The script uses `--root` or `RENDER_LAB_ROOT` and defaults to that checkout's release binary.
Set `RENDER_LAB_BIN` to select another build. The package launcher supplies both variables.
The server never builds the lab. `status` reports the root, executable, modification time
(Unix seconds) and RPC health. After a rebuild the next call starts a fresh session once
any running job ends. Open the demonstration again.

- Call `list_investigations` or `packages` to see what is installed. Use a package ID or
  `package:engine/feature` when a package provides several investigations.
- Call `session_open` with `package` and optionally `demo`, then `session_values_set`,
  `session_step` and `session_read` for a PNG. Available RPC methods become `session_*`
  tools with dots replaced by underscores. Keep stdin open until the replies arrive.
  To withdraw a queued call, send `notifications/cancelled` with its `requestId`.
  Closing stdin abandons queued calls, interrupts `session_wait` and requests cancellation
  of a running job. A draw already in progress keeps the GPU lock until it finishes.
- [Standalone queries](mcp/queries.md), script tools and `snapshot` run separate commands with
  a 120-second timeout. Use `query_resources` and `query_series` without a package. Other
  queries take a `package`. For example, `query_values` accepts optional `label` and `scope` filters.
  For `snapshot`, pass a local `page` such as `viewer:room` or `viewer-graph`. The package,
  `width` and `height` (64–8192 pixels) are optional. PNG paths and experiment outputs
  are temporary and disappear when the server exits. Self-test reports stay in `build/rpc`.
- [Check tools](mcp/checks.md) return structured reports. Only `selftest` needs the GPU.
- `experiment_plan(package, experiment)` lists the runs an experiment would make (the same JSON
  as `experiment --dry-run --json`). `experiment_run` runs the experiment as a job in the
  server's folder; with MCP 2025-11-25 pass `task: {}` for progress and `tasks/cancel`.
  `experiment_report(dir)` runs `tools/experiments/report.py` and returns the tables as JSON
  followed by the generated plots and image grid as PNGs. `experiment_plan` and `experiment_run`
  accept a file path, a package resource key, or inline TOML. See [experiments](mcp/experiments.md).
- [Story review tools](mcp/story.md) explain beats, check animation density, lint narration, compare prepared outputs and preview stills.
- `session_experiment` and `session_selftest` return a job number for `session_job_status`
  and `session_job_cancel` (argument `id`). Job numbers expire when the RPC process restarts.
  With MCP 2025-11-25, include `task: {}` in
  `tools/call` parameters to get a task ID for `tasks/get`, `tasks/result` and `tasks/cancel`. Use `tasks/list` to find tasks.
  Supply `_meta.progressToken` for progress notifications.
- GPU calls wait for the preceding job to finish, even after cancellation. The adapter and
  video builder share Cargo's `target/release/.cargo-lock` with release builds in the same
  checkout. If another process holds the lock for a second, GPU calls return `GPU busy`.
  Builds using a different target directory need separate coordination.

See the [tool guides](mcp/) for individual features and [Adding an MCP feature](adding-an-mcp-feature.md) for the module interface.

### Python tools in packages

A trusted package can ship a single file `tools/example.py` by adding this manifest entry.

```toml
[[provides]]
type = "tool"
key = "example"
runtime = "python3"
```

To offer setup instructions for a client, declare one `[[provides]]` with `type = "integration"`
per option. Give it a unique `key`, a localized `title-text` and a `tool` key from the same package.
A `command` array supplies the words before the quoted executable and tool arguments.
A `json-path` array wraps the launch entry in successive keys, with `[]` for a bare entry.
Choose one format per option. Add `prompt-text` with a Fluent key for instructions to prepend
to the generated text. The [MCP package](../packages/mcp/manifest.toml) uses this with `json-path = []`
so an agent receives the executable and argument list as data.

When the lab runs with an explicit root (`--root` or `RENDER_LAB_ROOT`), every generated launch passes that
absolute root with `--root`. A JSON entry also carries `RENDER_LAB_PACKAGES` in its `env` object when that
override is set; a command preview cannot carry an environment, so it appends a reminder naming the setting and
its value.

The lab cooks the script alongside the manifest. Only an explicit `render-lab tool example -- ARG`
runs it, with the user's permissions, inherited standard streams and the caller's working directory.
The lab sets `RENDER_LAB_BIN`, `RENDER_LAB_ROOT`, `RENDER_LAB_PACKAGE_DIR` and `RENDER_LAB_VERSION`.
Python runs in isolated mode. Keep the tool self-contained. Render Lab never installs dependencies.

The lab checks Python once on demand, looking on PATH for `python3` then `python`
(on Windows, `py -3`, `python`, then `python3`). To select an interpreter explicitly, set
`RENDER_LAB_PYTHON` to its absolute executable path in the client's environment and restart.
This overrides PATH. A gray dot means Python discovery is still running. An unavailable interpreter leaves the package active with an orange dot
and an explanation on the Packages page. `tools --json` and each package's `tools` in
`packages --json` and RPC report `available` and `reason`. The check covers the interpreter.
The script reports any additional dependency errors on stderr when run.

## Driving the lab from another program (`render-lab rpc`)

`render-lab rpc` speaks newline-delimited JSON-RPC 2.0 on stdin/stdout and keeps one offscreen viewer alive between
calls: open a demonstration once, set its values and camera, step frames, read images and inspected resources, query
the frame graph and GPU times, reload edited content, and run experiments and self-tests as jobs. Logs go to stderr;
`describe` lists every method with its parameters and result as JSON Schemas, and every error a client can receive:
each error answer's `data.kind` names it (several kinds share a code). A handler takes what its schema takes, so an
optional parameter is left out rather than sent as `null`. The interface is generic: it takes
package, investigation, demonstration, and value names as strings and reads what is installed at run time.

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"describe"}' \
  '{"jsonrpc":"2.0","id":2,"method":"open","params":{"package":"o3de_lighting:o3de/lighting","demo":"room"}}' \
  '{"jsonrpc":"2.0","id":3,"method":"step","params":{"frames":16}}' \
  '{"jsonrpc":"2.0","id":4,"method":"read","params":{"target":"viewport","maxSide":800}}' |
  cargo run --release -- rpc
```

- **Methods:** `describe`, `investigations`, `packages` (what `--list` and `packages --json` show), `open`, `step`,
  `read`, `values.list`, `values.set`, `camera.get`, `camera.set`, `graph` (as `graph --json`), `perf` (GPU time per
  pass), `reload`, `experiment`, `selftest`, `job.status`, `job.cancel`, `images.list`, and the demonstration methods
  below.
- **`packages`** and `packages --json` return the package ID in `id` (previously `name`) and the display name in `name`.
  Pass the ID to `open` and `--package`, for example `godot_ssr` for **Godot SSR**.
- **`read`** returns a base64 PNG or raw RGBA of the whole `frame`, the `viewport`, a named `view:<name>`, or the
  inspector's image of `<node>.<resource>` after that node, a resource as the frame leaves it (`resource:<name>`, the
  resources card's), or an image (`image:<key>`: a published image the demonstration draws now, or a PNG resource by
  its full key); `images.list` lists the targets with their kinds, its PNG resources only the open investigation's
  package's (another package's PNG is read by its full key all the same). `maxSide` downscales it. `rect` is in the source
  frame's pixels, `frame` counts the frames the session has drawn (16 after `open`'s settle), and reading an
  inspector image advances it by two. `open` settles the scene as the snapshot pages do, so `read` after `open` is the frame
  `home --snapshot --page viewer:<demo>` draws with the session's fixed settings (English, the default layout): a
  snapshot taken under a custom settings file draws that file's layout and language instead. A
  `viewer:<demo>?<key>=<value>&…` page sets the same values through the dock's own path, for comparing.
- **`reload`** re-cooks the checkout's packages and reads edited **shaders, text, scripts, and scenes** again,
  reopening the current demonstration with its values and camera kept. A broken edit is reported and the last good
  content keeps running. Package manifests, package code, `params.toml`/`demos/`, tagged WGSL values and struct
  layouts, `shading.toml`, and the environment/teapot/terrain decodes still need a restart.
- **`experiment` and `selftest`** run as child processes and answer a job id at once; `job.progress` and
  `job.finished` notifications report them, `job.status` carries their result (the self-test's report, the
  experiment's manifest and results), and `job.cancel` ends a run and what it started (the child's process group on
  Unix, its job object on Windows); its answer's `state` stays `running`, with `cancelling` set, until
  `job.finished` reports the run `cancelled`. A job is its connection's: another connection's `job.status` and
  `job.cancel` answer `unknown-job`, and closing a connection cancels the jobs it still runs. One GPU job runs at a time: while one does, drawing and loading
  methods answer `busy`. Their results go under `build/rpc/` unless a folder is named.
- **Demonstrating:** `caption.show`/`caption.clear` put a line of the agent's own (at most 500 characters on 6 lines) in a card
  at the bottom of the scene area, after the word "Agent"; `values.animate` and `camera.animate` move values or a
  camera from where they are over `seconds` (`easing` smooth or linear; whole numbers, flags, and choices jump at
  the end; a yaw turns the short way; the user's own drag stops a camera animation), answering their id at once or,
  with `wait`, once they end, with how (`ended`: `finished`, `cancelled`, `replaced` by another on the same
  demonstration, `moved` by your drag, `stopped` as the viewer left, the demonstration changed, or every agent
  did, or `interrupted` as the timeline's playback took its values or main camera; a camera track that moved both
  cameras reports `interrupted` if its main camera was taken, once its free camera ends or is moved);
  `values.animate` refuses an empty `values`; `animate.cancel` stops one; `wait` answers after `frames` drawn (on the window; a
  headless session draws only on `step`, and refuses it) or `seconds` passed;
  `ui.open` opens a dock tab, the panel, or the inspector on `<node>.<resource>`; `timeline.play`/`timeline.pause`
  drive a timeline the viewer has loaded.
- **Checks:** `python3 tools/rpc_check.py --all` (GPU) drives a session and compares its frames with the CLI's own
  stills; `tools/rpc_check.py --phase session|values|inspect|reload|jobs|demo` runs one phase, and `--transport
  listen` speaks to `rpc --listen` on its endpoint instead of stdin.
  `python3 -m unittest tools/test_rpc_check.py` tests its file names and text encoding without a GPU.
  `python3 tools/rpc_properties.py --all` (GPU) checks what must hold for any input, over every investigation
  (`--package` narrows it): every value refuses wrong types and numbers outside its range and draws at each end of
  it, a refused call changes nothing, a demonstration opens and draws the same twice and comes back the same after
  the others, every resource the frame graph names reads in the inspector, and every method refuses what its own
  `describe` schema refuses. The CI runs both on one investigation, on software Vulkan.

## Remote control: agents driving the lab you are watching

The desktop lab listens for agents on this computer: an agent signed in as you can open a demonstration in the window,
set its values and camera, read what the window draws, and show you captions and animations, with the same methods as
`render-lab rpc`. `describe` says which host answers (`live`, or `headless` for `rpc`) and which methods it does not
offer: on the window, `experiment` and `selftest` (they would start a second GPU process) and `reload` (the window
reloads edited shaders by itself). On the window, `open` answers once the demonstration is on screen and the
camera's opening glide has ended (another investigation goes through the homepage, which is not drawn in between),
`step` waits for the frames the window
draws, and a `read` of the `frame`, the `viewport`, or a `view:<name>` answers with the next frame drawn (the
inspector's images, resources, and `image:` targets answer at once); `width`, `height`, and `uiScale` are the window's. An `open`
that a later one replaced, whose demonstration the window left for another (you went elsewhere), or whose viewer
was left before it opened, is refused (`moved-on`) rather than left waiting; so is a `step`, frame `wait`, or frame
`read` whose demonstration the window left (another one, or another viewer) before drawing its frames. `open`
answers the demonstration's `instance` (each viewer and demonstration has its own); any method that needs an open
demonstration, and `wait`, take it as an optional `instance` parameter (its schema in `describe` lists it), and are
refused `moved-on` when the window no longer
shows that instance, so a client's later calls cannot run on a demonstration the user switched to in between. Once
the user has gone back to the homepage, a method that needs an open demonstration answers `not-open` instead, whatever
its `instance`: that check comes first.

- **Where:** a local socket in the user's runtime folder (`$XDG_RUNTIME_DIR/render-lab/<pid>.sock`, mode 600, in a
  folder of mode 700) or, on Windows, a named pipe only the user's account can open
  (`\\.\pipe\render-lab-<SID>-<pid>-<nonce>`, one nonce per listener); nothing listens on the network. A discovery file beside it,
  `<runtime>/<pid>.json`, names the endpoint, the host, the version, the protocol, the root, and the start time; a
  lab that has ended has its file removed by the next one. A connection from another user is refused.
- **Names:** an agent on the endpoint first says `hello` with a name of 1 to 32 characters (a name, or alpha, beta,
  agent1…); before that, only `describe` and `hello` answer (`unnamed`, -32014). A name another connected agent
  uses (case aside) is refused (`name-taken`, -32013, `data.connected` listing the names connected), and that
  connection is closed. A name is free again once its agent leaves. An agent's captions show its name.
- **What you see:** while an agent is connected, a robot in the upper left corner of the window shows their count;
  a click on it lists them, each with *Disconnect*, and *Disconnect all*; drag it anywhere. The agent's calls run between the window's frames, within a budget
  checked between calls, so a costly call (an inspector read renders and reads back on the window's thread) can
  delay your input by its own time; its answers are written by a thread of their own: an agent that stops reading them is disconnected. Once no agent is
  connected, its caption and animations end.
- **The setting:** Config → Agents → *Let agents control the lab* (on by default); `home --remote on|off` overrides it
  for one run. Snapshots and autotests never listen, except the `viewer-remote` snapshot below, which listens for
  its own check whatever the setting or `--remote` says.
- **Headless:** `render-lab rpc --listen` also serves the endpoint, sharing its one session with stdin, whose end
  still ends it. stdin's answers are written in order by a writer thread, so a parent that stops reading stdout
  cannot stall agents' replies. While more than 8 MiB of answers wait, stdin's next request waits too (at most two
  seconds, so stdin's end is still seen); once more than 64 MiB wait, the session ends rather than hold the agents
  up (one answer larger than that, such as a large raw frame, still goes). Once stdin ends, the process waits about two seconds for the
  writer to drain them (plain `rpc`, without `--listen`, waits as long as the writer makes progress, and gives up
  after two seconds without any, so a parent that closed stdin and never reads stdout does not keep it alive).
- **Checks:** `home --snapshot … --page viewer-remote` serves an offscreen viewer to a client on the endpoint and
  checks its answers; `python3 tools/rpc_check.py --attach` starts the desktop lab in a window (it needs a display)
  and drives it; with `--headless` it starts it headless instead, as the CI does.
- **Headless desktop lab:** `render-lab home --window headless` runs the desktop lab with no window and no display:
  nothing is drawn until an agent opens a demonstration, which the viewer then draws offscreen about sixty times a
  second, its calls run between frames as in a window. Only agents drive it; it runs until the process is ended.
- **While a timeline plays:** it draws its own shot, so a panel or inspector change (`ui.open`), an edit of the main
  camera (`camera.set`, `camera.animate`), and a `values.set` or `values.animate` are refused (`playing`, -32015) until
  `timeline.pause`; a tab alone opens. A value animation started before playback ends `interrupted`, as does a
  main-camera one; a free-camera animation keeps moving.

## Narrated videos

An investigation's narrated video is built by [`tools/video`](../tools/video/README.md) from its storyboard:

```bash
bash tools/video/setup.sh --gpu                                     # once: Piper and FFmpeg under .cache/
python3 tools/video/build.py --package o3de_lighting          # the narration and timeline the viewer plays
python3 tools/video/build.py --package o3de_lighting --lang zh-CN
python3 tools/video/build.py --package o3de_lighting --video  # also packages/o3de_lighting_narration/build/video/en/o3de-lighting.mp4
```
