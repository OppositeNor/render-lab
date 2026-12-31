# Standalone queries and snapshots

[Setup](../usage.md#mcp) · [Session tools](session.md) · [简体中文](queries.zh-CN.md)

Call `list_investigations` for package IDs, paths and titles. Use `packages` for installation
details. If a package supplies several investigations, select one with `package:engine/feature`.

Pass the selected `package` to `query_values`, `query_layout` or `query_graph` for JSON,
or to `check_scripts` for the script check's text. These calls leave the open demonstration
and its camera unchanged.

If a graph check fails, the tool error includes `exitCode`, `stderr` and the JSON
`report` when the command produced one.

For a PNG, call `snapshot` with a local `page` such as `loading` or `viewer:room`.
The optional `package` selects an investigation. Pages that support custom sizes accept
`width` and `height` from 64 to 8192 pixels. The response includes a PNG image block and
the file's temporary path in `path` and `originals`. Copy the file before the server exits.
