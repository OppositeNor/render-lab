---
name: render-lab-rpc
description: Drive Render Lab from a program or an agent over its JSON-RPC interface. Covers the three ways in (`render-lab rpc` on stdin/stdout, `rpc --listen` and the desktop lab's endpoint found through its discovery file, `home --window headless`), naming with `hello`, the workflow (describe, investigations, open, values, camera, step, read and look at the image, the inspector, graph, perf), demonstrating in the user's window (captions, value and camera animations, wait, ui.open, timelines), jobs (experiment, selftest), the error codes and kinds and what to do about each, and the rules (one GPU job at a time, no windows on the user's screen, attach to the user's lab only when asked). Also how to add or change a method and which checks to run. Use when asked to open, inspect, measure, or demonstrate something in the lab through RPC, to test a change by driving a session, to show the user something in their running lab, to write an RPC client, or to change the RPC interface (lab/src/rpc/).
---

# Driving the lab over RPC

Render Lab speaks **newline-delimited JSON-RPC 2.0**: one request per line in, one answer per line out. The same
methods answer on three hosts. `docs/usage.md` ("Driving the lab from another program" and "Remote control") is the
reference for users; this skill is how an agent uses it, and how to change it.

## 1. Choose the way in

| You want | Run | Host |
|---|---|---|
| A private offscreen session (tests, measurements, images to look at) | `render-lab rpc` (`cargo run --release -- rpc`), stdin/stdout | `headless` |
| The same, and other clients on the endpoint too | `render-lab rpc --listen` | `headless` |
| A desktop lab with no window (CI, a machine with no display) | `render-lab home --window headless` (remote control on), then connect to its endpoint | `live` |
| To show the user something in the lab they are watching | connect to their running lab's endpoint (**only when they ask**) | `live` |

- Never start the windowed lab (`render-lab home` with a window, `tools/rpc_check.py --attach` without `--headless`)
  on the user's screen to check something: use `rpc`, or `home --window headless`.
- Run one GPU job at a time: one session, render, or build. While a session runs an experiment or a self-test,
  drawing and loading methods answer `busy`.
- Build first (`cargo build --release --locked --offline`), and after a lab rebuild rebuild any local package's
  workspace too, or its investigation will not load.

### stdin/stdout

Start `target/release/render-lab rpc` (add `--package <name>` for a default package), write request lines, and read
answer lines. Logs go to stderr. A request's `id` comes back on its answer; notifications (`job.progress`,
`job.finished`) have no `id`. Stdin's end ends the session.

### The endpoint

A listening lab writes a discovery file, `<runtime dir>/<pid>.json`, naming its `endpoint`, `host`, `version`,
`protocol`, `root` (its checkout), and start time.

- **Where the runtime folder is:**
  - **Linux:** `$XDG_RUNTIME_DIR/render-lab`, else `$XDG_CACHE_HOME/render-lab/run`, else `~/.cache/render-lab/run`.
  - **macOS:** `$XDG_RUNTIME_DIR/render-lab` when it is set, else `$TMPDIR/render-lab-<uid>`.
  - **Windows:** `%LOCALAPPDATA%\render-lab\run`, else `%USERPROFILE%\AppData\Local\render-lab\run`.
  - With none of these set, the lab starts no listener: it never falls back to a temporary folder other users
    share.
  - `tools/rpc_check.py`'s `runtime_dir` finds it as the lab does (`lab/src/platform/dirs.rs`).
- **Which file:** pick the newest whose process is alive and whose `root` is the checkout you mean.
- **The endpoint:** a Unix socket path (connect with `AF_UNIX`), or a Windows named pipe (`\\.\pipe\render-lab-…`,
  opened as a file). `tools/rpc_check.py`'s `Endpoint` class does both.
- **Name yourself first:** on the endpoint, the first call is `hello` with a `name` of 1 to 32 characters. It is
  shown in the window's agent tag and on your captions. Before `hello`, only `describe` and `hello` answer
  (`unnamed`, -32014). A name another connected agent uses is refused (`name-taken`, -32013, `data.connected` lists
  the names), and the connection is closed: connect again with another name.

```python
import json, socket
sock = socket.socket(socket.AF_UNIX)
sock.connect(discovered["endpoint"])
stream = sock.makefile("rwb")
def call(id: int, method: str, params: dict | None = None) -> dict:
    stream.write((json.dumps({"jsonrpc": "2.0", "id": id, "method": method, "params": params or {}}) + "\n").encode())
    stream.flush()
    while True:
        answer = json.loads(stream.readline())
        if answer.get("id") == id:  # skip notifications
            return answer
call(1, "hello", {"name": "beta"})
```

## 2. The workflow

1. **`describe`**: every method with its parameter and result JSON Schemas, the error table, the `host`, and the
   methods this host does not offer (with why). Read it rather than guessing a method's parameters. Leave out an
   optional parameter you do not set: `null` is not a value of any of them (`parameter-type`).
2. **`investigations`** (and `packages`): what is installed. `open` takes `package` as the package or
   `<package>:<engine>/<feature>`.
3. **`open`** `{"package": "godot_ssr", "demo": "room", "width": 1280, "height": 720}`: loads and settles the scene as
   the viewer does. On a headless session, `read` right after `open` is the frame the `home --snapshot --page
   viewer:<demo>` page draws. On the window, `width`, `height`, and `uiScale` are the window's (`ignored` says so).
4. **`values.list`** then **`values.set`** `{"values": {"key": value}}`: numbers, flags, a vector's numbers, or a
   choice's option name. The answer reads back what each key is now (linked values follow).
5. **`camera.get`** / **`camera.set`** `{"main": {"yaw": 30, "pitch": 12, "distance": 4, "target": [0, 0.5, 0]}}`:
   yaw and pitch in degrees, yaw 0 looking down -Z (`lab/src/camera.rs`). `free` also takes `on`.
6. **`step`** `{"frames": n}`: draws n frames. Temporal effects (history, accumulation, denoisers) need frames to
   converge before a read means anything.
7. **`read`** `{"target": "viewport", "maxSide": 800}`: a base64 PNG (or `format: "raw"` RGBA).
   - **Targets:** `frame`, `viewport`, `view:<name>`; `<node>.<resource>` (the inspector's image of a resource
     right after a pass); `resource:<name>` (as the frame leaves it); `image:<key>` (a published image or a PNG
     resource). `images.list` lists them.
   - **Look at it:** decode it to a file and view it. A read you did not look at checks nothing.
   - **Keep it small:** use `maxSide`. A raw read of a large frame is a very long line.
8. **`graph`** (passes, reads and writes, lifetimes; as `render-lab graph --json`) and **`perf`** (GPU time per pass).
   Use the graph's node and resource names for inspector reads.

## 3. Demonstrating in the user's window

Only in a lab the user asked you to drive, and only after `hello`.

- **`caption.show`** `{"text": "…", "seconds": 8}`: at most 500 characters on 6 lines, shown after the word "Agent"
  and your name. `caption.clear` removes it. Say what the user is looking at, not what you are doing.
- **`camera.animate`** `{"main": {…}, "seconds": 2, "wait": true}` (or `free`) and **`values.animate`**
  `{"values": {"<key>": <value>}, "seconds": 2, "wait": true}` (its keys from `values.list`): move from where things
  are, as the window shows them.
  - **The answer:** with `wait`, it comes when the animation ends, with `ended`: `finished`, `cancelled`,
    `replaced`, `moved` (the user dragged that camera: stop and let them look), `stopped` (the viewer left or the
    demonstration changed), or `interrupted` (timeline playback took the values or the main camera). Without
    `wait`, you get its id at once; `animate.cancel` stops it.
- **`wait`** `{"seconds": 1.5}` or `{"frames": n}` (frames on the window only): pace a demonstration.
- **`ui.open`**: a dock tab (`tab`), the panel (`panel`: values, code, performance, graph, dag, resources, …), or the
  inspector on `<node>.<resource>` (`inspect`).
- **Timelines:** `timeline.play` and `timeline.pause` drive a timeline the viewer has loaded. While one plays it draws
  its own shot: `ui.open` with a panel or inspector, main-camera edits, `values.set`, and `values.animate` answer `playing`
  (-32015) until `timeline.pause`.
- **The user is in charge:** their drag ends your camera animation (`moved`), *Disconnect* in the agent tag ends
  your connection, and an `open` the user navigated away from answers `moved-on`, as does a `read`, `step`, or `wait`
  for frames when the window leaves that demonstration first (its pixels would be of another). Do not fight it:
  stop, or ask.
- **Keep to what you opened:** `open` answers the demonstration's `instance`. Pass it as `instance` to the later
  calls whose `describe` schema lists it (every method that needs an open demonstration, such as `step`, `read`,
  `values.set`, `camera.animate`, and `wait`): if the user has moved the window on since, the call is refused
  `moved-on` instead of running on whatever the window shows now. If the user went back to the homepage, those that
  need an open demonstration answer `not-open` instead: no demonstration is open to compare with.
- **When you are done:** clear your caption and disconnect. Your captions and animations end when the last agent
  leaves.

## 4. Jobs

`experiment` `{"file": "<package>.experiment/<name>"}` and `selftest` run as child processes and answer a job id at
once.
- **Progress:** `job.progress` and `job.finished` notifications report them, and `job.status` carries the result.
- **Cancelling:** `job.cancel` ends the run and what it started; `state` stays `running` with `cancelling` set until
  `job.finished` says `cancelled`.
- **Whose:** a job belongs to the connection that started it. Another connection's `job.status` and `job.cancel`
  answer `unknown-job`, and a connection that leaves cancels its running jobs.
- **Where:** on the window they are `unavailable` (they would start a second GPU process), and so is `reload` (the
  window reloads edited shaders itself). Use `render-lab rpc` for them.
- The `experiments` skill covers the experiment files themselves.

## 5. Errors

Every error answer has `code`, `message`, and `data.kind`, a name for what went wrong. Several kinds share a code, so
route on `data.kind`. `data` adds what a client needs: the parameter, the `key` and its `range`, the names `known`,
the agents `connected`. `describe`'s `errors` lists every code and kind a client can receive.

| Code | Kinds | Means | Do |
|---|---|---|---|
| -32700, -32600, -32601 | `parse`, `invalid-request`, `method-not-found` | the line is not a JSON-RPC 2.0 request, or no such method | fix the request; `describe` lists the methods |
| -32600 | `already-named` | this connection said `hello` already | say it once |
| -32602 | `parameters`, `unknown-parameter`, `missing-parameter`, `parameter-type` | `params` is not an object; a parameter is unknown, missing, of the wrong type, or outside the schema's range | fix the call from `describe`'s schema |
| -32602 | `bad-value`, `bad-name` | a value of the wrong shape for its key; a `hello` name that is empty or too long | see `data.key` / the message |
| -32602 | `unknown-target`, `unknown-node`, `unknown-resource`, `unknown-view`, `unknown-image`, `unknown-tab`, `unknown-panel` | a `read` target, an inspector name, a view, an image, a dock tab, or a panel that does not exist | pick one from `data.known` (or `graph`, `images.list`) |
| -32603 | `internal` | the method failed inside the lab | read the message; report it |
| -32000 | `not-open` | nothing is open | `open` first |
| -32001, -32003, -32005 | `unknown-investigation`, `unknown-demo`, `unknown-value` | no such name | list them (`investigations`, `values.list`) |
| -32002 | `unavailable-investigation` | it cannot run on this machine | pick another |
| -32004 | `load-failed` | the scene did not load | read the message; check the package with `render-lab packages` |
| -32006 | `out-of-range` | the value is outside its range | `data.range`, or `values.list` |
| -32007 | `busy` | a job runs | wait for `job.finished`, or `job.cancel` |
| -32008, -32009, -32010, -32011 | `unknown-job`, `reload-failed`, `gpu-unavailable`, `io` | as named | read the message |
| -32012 | `unavailable` | the host does not offer the method (its `describe` entry's `unavailable` says why: use `render-lab rpc`), **or** the call cannot work in this state: a timeline method with no timeline loaded, a headless `wait` for frames (use `step`) | read the message: it says which |
| -32012 | `moved-on` | on the window, an `open` replaced by a later `open`, or whose viewer the user left or moved to another demonstration; a `read`, `step`, or frame `wait` whose demonstration the window left before drawing its frames; a call whose `instance` is no longer the one shown | ask, or `open` again if that is still wanted |
| -32013, -32014 | `name-taken`, `unnamed` | endpoint naming | `hello` with a free name |
| -32015 | `playing` | a timeline plays | `timeline.pause` first, or leave it |

A refused call changes nothing (`tools/rpc_properties.py` checks this).

## 6. Changing the interface

The methods live in `lab/src/rpc/methods.rs` (the table, `describe`, the errors) and `lab/src/rpc/methods/`
(`session.rs`, `demo.rs`, `jobs.rs`). The hub is `lab/src/rpc/hub.rs` and `lab/src/rpc/host.rs` borrows the
viewer runtime for a poll. The controller in `lab/src/viewer/control/rpc.rs` holds the hub, dispatch and pending
frame waits. The transports live in `lab/src/rpc/server.rs` and `lab/src/remote/`.
- **Contract:** each method's schema is a public contract. `describe` must accept exactly what the handler accepts,
  because `tools/rpc_properties.py` sends what the schema refuses and expects `-32602`.
- **A new refusal:** a new code goes into `lab/src/rpc/protocol.rs`; every new kind (a new code's, or another kind
  on an existing code) goes into `describe`'s `errors` in `lab/src/rpc/methods.rs`, this skill's table, and
  `docs/usage.md`. `tools/rpc_check.py` and `tools/rpc_properties.py` fail on an error whose code and kind
  `describe` does not list.
- **State changes:** a handler changes the viewer only by sending a `Msg` (`Source::Agent`) through `Viewer::send`;
  `update` (`lab/src/viewer/model/update.rs`) holds the rules, `refuse_while_playing` and the no-timeline rule, and
  `refusal_error` (`lab/src/rpc/backend.rs`) turns its refusal into the method's error. A handler whose errors'
  order needs a rule before its own checks asks `refuse_while_playing` at that point.
- **Both modes:** a method must behave the same on `headless` and `live`, or be listed as unavailable on one with a
  reason.
- **Docs:** document a method in `docs/usage.md`.

## 7. Checks

- **Work done through RPC** (an image, a measurement, a demonstration):
  - every answer is a result, not an error;
  - every image you rely on was decoded and looked at;
  - values read back as you set them;
  - in the user's window: your caption is cleared and you disconnected.
- **A change to the interface** (GPU, one at a time):

```sh
python3 tools/rpc_check.py --all                       # stdin/stdout; --allow-dirty with uncommitted edits
python3 tools/rpc_check.py --all --transport listen    # the same on the endpoint
python3 tools/rpc_check.py --attach --headless         # the desktop lab, headless, driven on its endpoint
python3 tools/rpc_properties.py --all                  # every value, method schema, and refusal (--package narrows)
python3 -m unittest tools/test_rpc_check.py tools/test_rpc_properties.py
cargo run --release -- home --snapshot /path/to/remote.png --page viewer-remote   # the live host offscreen
```

Changes to `lab/` also need the frame identity check (`AGENTS.md`, Validation).
