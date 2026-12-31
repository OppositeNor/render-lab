# Offscreen images

[Usage](../usage.md) · [简体中文](frames.zh-CN.md)

These tools render independently of the open session. Each returns text with the full-size
`originals` paths followed by PNG images. The files last until the server exits.

| Tool | What it returns |
| --- | --- |
| `snapshot(page, package?, width?, height?)` | One offscreen page. `path` is the same image as `originals[0]`. Width and height each accept 64–8192 pixels. Its description includes the running binary’s `home --help` page syntax. |
| `demo(package, demo)` | The `viewer:<demo>` page. |
| `timeline_frames(package, timeline, frames, size?)` | Stills from a local timeline JSON, in the requested zero-based order. Use a size such as `1280x720` or `720p`. |
| `compare(a, b)` | Both images and their absolute difference, plus the count of pixels that differ in any RGBA channel. An alpha difference brightens all three channels of the difference image. |

Snapshots exclude `viewer-remote` and `select-download-install` because they start a listener or install a package.
For `compare`, supply a snapshot object such as `{"page":"fields"}` or a local PNG path for
each input. Both must have the same dimensions. PNGs can have up to 8 bits per channel.
The tool rejects 16-bit PNGs because conversion could hide differences. All four tools accept `max_side` in pixels
to shrink returned previews while preserving the originals and comparing at full resolution.
Comparison and resizing require Pillow in the interpreter selected by `RENDER_LAB_PYTHON`.
