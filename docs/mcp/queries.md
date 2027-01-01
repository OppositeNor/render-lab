# Standalone queries and snapshots

[Setup](../usage.md#mcp) · [Session tools](session.md) · [简体中文](queries.zh-CN.md)

Call `list_investigations` for package IDs, paths and titles. Use `packages` for installation
details. If a package supplies several investigations, select one with `package:engine/feature`.

These tools run independently of the open demonstration and its camera. They return the same JSON
as the CLI, except for the two script tools that return text. A `?` marks an optional argument.

| Tool | Result |
| --- | --- |
| `query_resources()` | Installed resources with full keys, locations, sizes and build status. |
| `query_series()` | Ordered parts, timeline counts and knowledge carried over from earlier parts. |
| `query_values(package, label?, scope?)` | Value declarations matching both filters. Use a scope such as `camera` for keys starting with `camera.`. |
| `query_layout(package)` | WGSL layouts and their checks against Rust records. |
| `query_graph(package)` | The render graph and its checks. |
| `query_story_keys(package)`, `query_story_schema(package)` | Story cue keys or their detailed types, constraints and omissions. |
| `query_text(package, lang)` | A resolved text table for a language such as `en` or `zh-CN`. The package need only provide text. |
| `query_choices(package)` | Choice names, indexed options and generated WGSL files. |
| `query_actions(package)` | Actions, their argument types and required flags, and click handlers. |
| `query_clips(package)` | Clips and tracks with times in seconds. A run of zero seconds continues indefinitely. |
| `query_images(package)` | Story image keys, annotations and shader image kinds with parameter defaults. |
| `query_knowledge(package, known?, levels?)` | Audience split by chapter. Pass a nonempty array of topic keys or full names to override the stored audience. Set `levels` to true for nearby audiences. |
| `script_stubs(package, name?)` | Script imports and their paths, or the named import's source as plain text. |
| `check_scripts(package)` | Script check output as text. |

The CLI accepts `--json` on `choices`, `actions`, `clips`, `images`, `knowledge` and `series`.
A failed graph, knowledge or series check returns a tool error with `exitCode`, `stderr` and
the JSON `report` when the command produced one.

For a PNG, call `snapshot` with a local `page` such as `loading` or `viewer:room`.
The optional `package` selects an investigation. Pages that support custom sizes accept
`width` and `height` from 64 to 8192 pixels. The response includes a PNG image block and
the file's temporary path in `path` and `originals`. Copy the file before the server exits.
