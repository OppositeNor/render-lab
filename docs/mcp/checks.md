# Check reports

[Setup](../usage.md#mcp) · [Queries](queries.md) · [简体中文](checks.zh-CN.md)

Each check returns JSON in the text block and, on clients that support it, in
`structuredContent`. Read `passed`, `exitCode`, the CLI's `report` and the list of
`problems`. A failed check sets `isError` and keeps its findings. Each problem includes
a message and the location the checker supplied. A translation may have a locale and key,
a math finding a scene and frame, and a script error a file, line and column.

Only `selftest` waits for the GPU. The other checks can run during a render.
Paths are local to the server. Use `list_investigations` to select a package.

| Tool | Arguments |
| --- | --- |
| `selftest` | Pass `package` and optionally a `timeline` file path. Wait up to ten minutes for the comparisons. |
| `script_check` | Pass `package` to check scripts and list hooks. The older `check_scripts` returns plain text. |
| `math_check` | Pass `package` and optionally a `scene` name and a `timeline` file path. |
| `formulas` | Supply `files`, a nonempty list of Fluent or timeline paths. |
| `i18n_check` | Pass `{}` to check installed translations and font coverage. |
| `story_check` | Pass `package` and exactly one of `document` or `timeline` as a JSON object or JSON text. The tool sends it over stdin. |
| `lamlet` | Use `mode` of `ir` with inline Lamlet source in `document` and optional `keys`, or `vocab` with a module `name` and a `keys` array. Both accept an optional `package` and `imports` mapping module names to file paths. |

For example, call `story_check` with the following arguments. The source location
travels with the cue so the diagnostic points to line 9 of the storyboard.

```json
{
  "package": "godot_ssr",
  "document": {
    "renderLabStory": 1,
    "cues": [{
      "source": {"file": "storyboard.lam", "line": 9, "column": 2},
      "key": {"params": {"noSuchValue": 1}}
    }]
  }
}
```
