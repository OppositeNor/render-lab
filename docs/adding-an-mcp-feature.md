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

## 2. Add a module

Give each feature its own files. For example, an introspection change can add
`packages/mcp/tools/features/queries.py`, `tools/mcp_tests/test_queries.py` and
`docs/mcp/queries.md` with its `queries.zh-CN.md` translation. The [collection](../packages/mcp/resources.toml)
ships the whole feature directory. CI discovers the tests. Neither needs a per-feature entry.

The [registry](../packages/mcp/tools/features/__init__.py) imports immediate Python modules
in filename order and calls each module’s `register(registry)`. Use a valid Python identifier
for the filename. A leading underscore reserves a helper. Only put trusted package code here.
The lab runs it with the user's permissions. Keep outputs and tests outside this directory.
Restart the server after changing a feature.

This example shows how the existing `query_values` tool could be registered on its own. The example assumes a successful exit.
For commands where a nonzero exit can still carry findings, inspect `utils.run_cli` as described below.

```python
import json

from . import Context, Object, Registry, utils


def values(ctx: Context, args: Object) -> Object:
    report = ctx.cli("values", "--json", package=args["package"])
    return utils.content(json.loads(report))


def register(registry: Registry) -> None:
    schema = utils.parameters(["package"], package={"type": "string", "minLength": 1})
    registry.add("query_values", "List an investigation's values.", schema, values, gpu=False)
```

A public name belongs to one module. A duplicate stops registration, including collisions with
generated session tools. Keep package IDs out of defaults, descriptions and enums. Use
`query_resources` for the package catalog and `graph_resources` for an image of a frame’s resources.

## 3. Choose how to register

| Registration | Handler and result |
| --- | --- |
| `registry.add(name, description, schema, handler, gpu=...)` | The synchronous handler takes `(ctx, args)` and returns an MCP tool result. Set `gpu=True` if any supported call can draw. |
| `registry.add(..., gpu=False, concurrent=True)` | Use only for independent CPU tools that can run during a draw without accessing the shared RPC session. See [checks.py](../packages/mcp/tools/features/checks.py). |
| `registry.session("camera.get")` | Generates `session_camera_get` from an available RPC method. The binary validates arguments and supplies the description, schema and GPU flag. See [session.py](../packages/mcp/tools/features/session.py). |
| `registry.forward(name, description, schema, method, prepare)` | A custom tool over an available RPC method. The synchronous `prepare(ctx, args)` returns RPC parameters. The host sends them on the existing connection and owns the result. |

The session module already registers every available RPC method. For example, when the
connection offers `reading.status`, the catalog includes `session_reading_status` automatically.
Use `forward` with a distinct name for a custom interface, such as an experiment that first
writes an inline document to `ctx.directory`. Both routes require the method to be available.
Leave connection-specific job IDs, progress, cancellation and child cleanup to the host.

`utils.parameters(required, **properties)` makes a closed object schema. For standalone and
forwarded arguments the [validator](../packages/mcp/tools/features/_schema.py) checks typed
objects with required fields and additional properties, arrays with items and a minimum count,
strings with a minimum length, bounded integers and numbers, booleans, enums and `oneOf`.
Check any further constraints in the handler. Raise `ValueError` with the field and the reason.

## 4. Run commands and return results

- `ctx.cli(*args, package=..., timeout=120, stdin=...)` runs the selected binary with an argument
  list and returns UTF-8 text. Supply bytes for an input document. The default closes stdin.
  For a report like `layout --json`, use `utils.run_cli(*args, package=..., env=ctx.env)` to
  inspect the exit code and both byte streams before deciding whether a check completed.
- `ctx.snapshot(page, package, width=..., height=...)` returns a PNG path. Use
  `images(paths, metadata, max_side=...)` from the feature package to return ordered PNG blocks
  and the full-size `originals` paths. Only resizing requires Pillow. Use `utils.content(value)`
  for JSON and `utils.content(details, True)` for a tool error.
- The host creates `ctx.directory` on first use. Write each call’s files there. Successful
  outputs last until shutdown. Failed standalone calls discard their own files. Import optional
  dependencies inside handlers so an absent dependency affects only its tool.
- For a script, select its path in the feature and pass explicit arguments, the host environment,
  a timeout and isolated outputs. Never build implicitly. A story preview needs `--binary`,
  `--prepare-dir` and `--cached-audio-only`. Full video builds stay outside MCP.

### Adapter integration

[The server](../packages/mcp/tools/mcp.py) builds `features.catalog(methods, env=...)` from
`describe` and returns `registry.tools.values()` in `tools/list`. Keep `registry.routes` private.
Look up `route.gpu` before dispatch and `route.method` for RPC job policy. Call
`registry.invoke(name, args, output_root)`. Send an `RpcCall` through the session, otherwise
return the tool result directly. Preserve RPC error codes, kinds and details.

The host runs synchronous feature handlers in worker threads. Direct session routes return
an `RpcCall` immediately. Status and job controls stay responsive while other calls queue.
The host refreshes the catalog after a rebuild and rechecks the route and schema after waiting
for the GPU. It holds the shared lock until the worker or child exits, including after cancellation.
For a `package` property the host checks the selected investigation against `--list`.
A command that accepts packages without investigations, such as `text`, can register with
`requires_investigation=False`. Its CLI must validate the package ID. The host still checks
qualified `package:engine/feature` selectors.

## 5. Verify

Build the release binary once. Run these from the repository root, one GPU suite at a time.

```sh
python3 -B -m unittest tools/test_package_tools.py
python3 -B -m unittest discover -s tools/mcp_tests
RENDER_LAB_TEST_GPU=1 python3 -B -m unittest discover -s tools/mcp_tests
python3 tools/check_sizes.py
```

Use [McpTestCase](../tools/mcp_tests/support.py) for cooked stdio checks. Cover listing,
a successful call, invalid arguments and failure recovery. Compare JSON to the CLI and PNGs
by decoded pixels. For a standalone command, verify the open demo and camera survive it.
Follow [the repository checks](../AGENTS.md#validation) for changes to Rust or resources.
