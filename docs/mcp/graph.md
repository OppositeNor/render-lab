# Frame graph and inspection

[Usage](../usage.md) · [简体中文](graph.zh-CN.md)

These tools inspect an installed investigation's frame graph or render views of it. Each
standalone call runs the binary with `--package`; drawing tools open their own offscreen
viewer and leave the open demonstration, values, and camera unchanged. Image tools return
text metadata with the full-size `originals` paths followed by a PNG block. The original files
last until the server exits.

| Tool | What it returns |
| --- | --- |
| `frame_graph(package)` | The frame as a render graph: passes in order, each pass's reads and writes, resources and their lifetimes, culled nodes, and the WGSL check. Same as `graph --json`; findings JSON is kept even when the command exits nonzero. |
| `pass_source(package, node)` | The WGSL a pass is compiled from: its entry points and the declarations they use, each piece under its file and line. Returns raw WGSL text. |
| `inspect(package, node, resource, show?, params?)` | A PNG of a frame-graph resource right after a node, as the `viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&...]` page shows it. `params` maps names to a number or a nonempty list of numbers, or is a query string. |
| `dag(package, demo?, nodes?)` | A PNG of the frame graph as a DAG with each pass's result on its card, calling out the given nodes. |
| `graph_resources(package, demo?, nodes?)` | A PNG of every frame resource as a card, as the frame leaves it, calling out the given nodes. |
| `performance(package, demo?)` | The RPC `perf` JSON. Opening settles 16 frames with timing on, then 60 more frames are drawn; per-pass mean and p95 cover up to the latest 30 measured frames, `lastMs` is the last measured frame, and `totalsMs` and `framesMs` hold collected GPU totals and recent wall-clock intervals. |

`pass_source` accepts node names beginning with `-`, such as `--help`. For `dag` and
`graph_resources`, `nodes` is an optional list of frame-graph node names.
