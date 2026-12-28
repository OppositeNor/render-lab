# Adding an MCP feature

[Render Lab](../README.md) · [Build](../BUILD.md) · [简体中文](adding-an-mcp-feature.zh-CN.md)

The [MCP package](../packages/mcp/manifest.toml) provides a stdio server. See the
[setup instructions](usage.md#mcp) to connect a client. The lab launches a Python tool and
provides the [RPC interface](usage.md). The package owns MCP initialization, tool selection
and the conversion of RPC results to MCP content.

A feature is a group of related tools. Start with one operation an agent needs, such as
“check whether my Rust records match the shader layout without disturbing the open demo.”
Write down its inputs, result, side effects and GPU use before choosing how to run it.

## 1. Choose the backend

| What the tool needs | Where to start |
| --- | --- |
| The current demonstration, values, camera or frame | Look up the method in RPC `describe`. An available method can become a generated `session_*` tool. |
| Information about a named package, independent of the open demo | Use a standalone CLI command. Prefer its JSON output. |
| A report or preview already produced by a Python script | Call the script through the shared runner with explicit inputs and output paths. |
| A new operation on the running viewer | Add it to the lab's RPC interface first so other clients can use it too. |

Check the methods the installed binary offers from the repository root.

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"describe","params":{}}' |
  target/release/render-lab rpc
```

The [method table](../lab/src/rpc/methods.rs) supplies parameter schemas, availability in the current mode,
`needsSession` and `draws`. For example, `perf` already gives per-pass timings for the open demo.
Before adding a wrapper, check what the result contains. Some result schemas specify only
“object” or “array”. Images and jobs need explicit handling.

If you add an RPC method, keep the schema and handler in agreement. The method should behave
the same in `headless` and `live` modes or report why it is unavailable. Document errors in
`describe` and [the usage guide](usage.md). Follow the [RPC guide](../.agents/skills/render-lab-rpc/SKILL.md)
for the interface checks.

For a read, use the [viewer queries](../lab/src/viewer/view/query.rs). For an edit, follow
[`values.set`](../lab/src/rpc/methods/session.rs). Wrap the [`Change`](../lab/src/viewer/msg.rs)
in a `Msg` with `Source::Agent` and pass it to [`Viewer::send`](../lab/src/viewer/runtime/effects.rs).
[`update`](../lab/src/viewer/model/update.rs) validates the change and is the model’s only writer.
Map any `Refusal` to an RPC error in [the backend](../lab/src/rpc/backend.rs). Request I/O
through an [`Effect`](../lab/src/viewer/effect.rs) that the runtime executes.

## 2. Expose an RPC method

When the server reads `describe`, `catalog` converts each available method to a tool.
For example, `camera.get` becomes `session_camera_get`. Descriptions, parameter schemas
and drawing flags come from the binary. Check for name collisions and review any arguments
that let a caller select an executable or output path. Add server-controlled arguments to
`PRIVATE` and supply them in `Server.call`.

Use `call` for results that need conversion. For example, `session_read` offers only PNG,
so `catalog` removes the format choice and `call` requests PNG at a default maximum side
of 1024 pixels. It returns the image and a separate text block with the frame metadata.
RPC failures become tool errors with their code and details intact.

Run `python3 -m unittest tools/test_package_tools.py` after a release build. Extend
`test_mcp_stdio` with your tool's schema, a call and an error case. Set `RENDER_LAB_TEST_GPU=1` to include the offscreen test. For a GPU operation,
open a demo first and verify that subsequent calls use the same session. Run GPU checks
one at a time. Run `python3 -m unittest tools/test_mcp.py` for the adapter tests without a GPU.

### Standalone queries

Take `query_layout` from the [introspection proposal](https://github.com/OppositeNor/render-lab/issues/44).
It takes one required string, `package`, and returns the lab's `wgsl` and `checks` fields.
It needs no GPU or open demo. Try the underlying command with an installed investigation.

```sh
target/release/render-lab --list
target/release/render-lab --package godot_ssr layout --json
```

The [CLI implementation](../lab/src/cli/report.rs) returns the checks even when a record
mismatches. Preserve that distinction. A mismatch is a completed check with a finding.
A failed launch or malformed JSON means the tool could not obtain a report.

Add a fixed command and its description to `QUERIES` for another JSON query.
`Lab.validate` checks the package selector at runtime. `Lab.standalone` passes the command
as an argument list and handles text and image results separately. Keep example package
names out of defaults, descriptions and schema enums.

## 3. Handle shared state and output

- **Session tools** use the adapter's persistent RPC connection. Forward the `instance`
  returned by `open` when a call depends on that demo. It detects a replaced demo.
  Two clients can still edit the same demo, so use separate sessions for independent work.
  A standalone query must leave the session untouched.
- **GPU work** goes through `Server.invoke`. Include new drawing commands in its GPU check.
  The adapter, release builds and video builder share `target/release/.cargo-lock`.
  Keep status and cancellation available while a job holds it.
- **Long jobs** such as `experiment` and `selftest` return a job ID. Keep the originating
  connection alive, forward progress and use `job.status` and `job.cancel` on that connection.
  Release the GPU only after the job reaches a terminal state. A cancellation request can
  return while the child is [still running](../lab/src/rpc/methods/jobs.rs).
- **Images and files** belong in a separate directory per call. Return PNGs as image
  content and keep originals for pixel comparisons. Scale only the requested preview.
  For story previews, pass `--binary`, `--prepare-dir` and `--cached-audio-only` to
  [the video builder](../tools/video/build.py) to avoid an implicit build and isolate outputs.
- **Failures** should retain RPC error codes, kinds and details, or CLI exit status and
  relevant stderr. Apply timeouts in the runner. Never build the lab implicitly.

## 4. Verify the feature

Extend `tools/test_package_tools.py`. For `query_layout`, use a fake
runner first, then compare with the installed binary.

| Case | Expected observation |
| --- | --- |
| List tools | One `query_layout` with required string `package`. No public `ctx` or fixed package list. |
| Call with an installed package | The runner receives `["--package", package, "layout", "--json"]` and takes no GPU lock. |
| Missing or unknown package | A useful error before the layout command runs. |
| Mismatch, invalid JSON, timeout | The mismatch survives in `checks`. The other two cases return tool errors. |
| End to end | The structured result equals the parsed CLI output for the same package. The open demo, values and camera remain unchanged. |

For images compare decoded pixels. For jobs test cancellation followed by another GPU call.
Run GPU tests one at a time, offscreen. Run `python3 tools/check_sizes.py` after Python changes
and follow [the repository checks](../AGENTS.md#validation) for Rust changes.

When several contributors work in parallel, agree on the names, schemas and shared helpers
first. Give each feature its own module and tests. One integrator can wire up registration,
check for collisions and run the GPU tests in sequence.
