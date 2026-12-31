"""End-to-end tests against the release binary. GPU and Pillow checks are optional."""

import base64
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import zlib

from packages.mcp.tools.features import Context, frames
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab

try:
    from PIL import Image
except ImportError:
    Image = None

requires_pillow = unittest.skipIf(Image is None, "requires Pillow")


class FrameTools(McpTestCase):
    def test_image_catalog(self) -> None:
        tools = self.tools()
        for name in ("snapshot", "demo", "timeline_frames", "compare"):
            self.assertIn("max_side", tools[name]["inputSchema"]["properties"])
        self.assertEqual(tools["snapshot"]["inputSchema"]["required"], ["page"])
        for page in ("viewer:<demo>", "viewer-timeline@<frame>[+<frames>]", "viewer-performance"):
            self.assertIn(page, tools["snapshot"]["description"])

    def test_render_progress_and_failures(self) -> None:
        with tempfile.TemporaryDirectory() as root, patch("subprocess.run") as run:
            ctx = Context(Path(root), {"RENDER_LAB_BIN": "lab"})
            args = {"package": "godot_ssr", "timeline": "story.json", "frames": [2]}
            run.return_value = subprocess.CompletedProcess([], 0, b"", b"GPU: test device\n")
            with self.assertRaisesRegex(ValueError, "did not produce frame 2"):
                frames.timeline_frames(ctx, args)
            path = ctx.directory / "frame-000002.png"
            path.write_bytes(b"frame")
            result = frames.timeline_frames(ctx, args)
            self.assertEqual(base64.b64decode(result["content"][1]["data"]), b"frame")
            run.return_value = subprocess.CompletedProcess([], 1, b"", b"render failed")
            with self.assertRaisesRegex(RuntimeError, "exited with 1: render failed"):
                frames.timeline_frames(ctx, args)

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    @requires_pillow
    def test_mcp_demo(self) -> None:
        calls = [
            ("session_open", {"package": "godot_ssr", "width": 640, "height": 360}),
            ("session_camera_get", {}),
            ("demo", {"package": "godot_ssr", "demo": "blur", "max_side": 256}),
            ("session_camera_get", {}),
        ]
        replies = self.exchange([
            {"id": i, "method": "tools/call", "params": {"name": name, "arguments": args}}
            for i, (name, args) in enumerate(calls, 1)
        ])
        for reply in replies:
            self.assertFalse(reply["result"]["isError"], reply["result"]["content"][0])
        self.assertEqual(replies[1]["result"], replies[3]["result"])
        preview = base64.b64decode(replies[2]["result"]["content"][1]["data"])
        self.assertEqual(int.from_bytes(preview[16:20], "big"), 256)

    def test_image_errors(self) -> None:
        for name, args, message in [
            ("snapshot", {"page": "title", "max_side": False}, "integer"),
            ("snapshot", {"page": "title", "width": 63}, "width"),
            ("snapshot", {"page": "viewer-remote"}, "local offscreen"),
            ("demo", {"package": "godot_ssr"}, "demo"),
            ("demo", {"package": "godot_ssr", "demo": " "}, "nonblank"),
            ("compare", {"a": {"page": " "}, "b": "b.png"}, "nonblank"),
            ("timeline_frames", {"package": "godot_ssr", "timeline": "t", "frames": []}, "array"),
            ("compare", {"a": {"page": "title", "extra": 1}, "b": "b.png"}, "extra"),
            ("snapshot", {"page": "title", "package": "missing-investigation"}, "missing-investigation"),
        ]:
            with self.subTest(name=name):
                result = self.tool(name, args)
                self.assertTrue(result["isError"])
                self.assertIn(message, result["content"][0]["text"])

    @requires_pillow
    def test_compare_rgba(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            a, b = Path(root) / "a.png", Path(root) / "b.png"
            image = Image.new("RGBA", (4, 2), "black")
            image.save(a)
            image.putpixel((0, 0), (0, 0, 0, 0))
            image.putpixel((1, 0), (10, 20, 30, 255))
            image.save(b)
            args = {"a": str(a), "b": str(b)}
            blocked = self.tool("compare", {"a": {"page": "select-download-install"}, "b": str(b)})
            self.assertTrue(blocked["isError"])
            self.assertIn("local offscreen", blocked["content"][0]["text"])
            result = self.tool("compare", args)
            self.assertFalse(result["isError"], result["content"][0])
            info, _, _, diff = result["content"]
            self.assertEqual(json.loads(info["text"])["different_pixels"], 2)
            with Image.open(BytesIO(base64.b64decode(diff["data"]))) as pixels:
                self.assertEqual(pixels.getpixel((0, 0)), (255, 255, 255))
                self.assertEqual(pixels.getpixel((1, 0)), (10, 20, 30))
            preview = self.tool("compare", dict(args, max_side=2))
            self.assertEqual(json.loads(preview["content"][0]["text"])["different_pixels"], 2)
            for block in preview["content"][1:]:
                with Image.open(BytesIO(base64.b64decode(block["data"]))) as pixels:
                    self.assertEqual(pixels.size, (2, 1))
            # Change only the header's dimensions and checksum to exercise Pillow's size guard.
            png = bytearray(b.read_bytes())
            png[16:24] = (20000).to_bytes(4, "big") * 2
            png[29:33] = zlib.crc32(png[12:29]).to_bytes(4, "big")
            b.write_bytes(png)
            refused = self.tool("compare", args)
            self.assertTrue(refused["isError"])
            self.assertIn("Cannot decode", refused["content"][0]["text"])

    @requires_pillow
    def test_compare_grayscale_transparency(self) -> None:
        def chunk(kind: bytes, data: bytes) -> bytes:
            return len(data).to_bytes(4, "big") + kind + data + zlib.crc32(kind + data).to_bytes(4, "big")

        with tempfile.TemporaryDirectory() as root:
            a, b = Path(root) / "a.png", Path(root) / "b.png"
            for depth, sample in ((1, 1), (2, 3), (4, 7), (8, 3)):
                with self.subTest(depth=depth):
                    # Pack one grayscale sample in the high bits of an unfiltered PNG scanline.
                    ihdr = struct.pack(">IIBBBBB", 1, 1, depth, 0, 0, 0, 0)
                    header = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
                    row = bytes([0, sample << (8 - depth)])
                    data = chunk(b"IDAT", zlib.compress(row)) + chunk(b"IEND", b"")
                    a.write_bytes(header + data)
                    b.write_bytes(header + chunk(b"tRNS", sample.to_bytes(2, "big")) + data)
                    result = self.tool("compare", {"a": str(a), "b": str(b)})
                    self.assertFalse(result["isError"], result["content"][0])
                    info, opaque, transparent, _ = result["content"]
                    self.assertEqual(json.loads(info["text"])["different_pixels"], 1)
                    gray = sample * 255 // ((1 << depth) - 1)
                    for block, alpha in ((opaque, 255), (transparent, 0)):
                        with Image.open(BytesIO(base64.b64decode(block["data"]))) as pixels:
                            self.assertEqual(pixels.getpixel((0, 0)), (gray, gray, gray, alpha))

    @requires_pillow
    def test_compare_rejects_16_bit_pngs(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            a, b = Path(root) / "a.png", Path(root) / "b.png"
            Image.new("I;16", (1, 1), 1000).save(a)
            Image.new("I;16", (1, 1), 1001).save(b)
            result = self.tool("compare", {"a": str(a), "b": str(b)})
            self.assertTrue(result["isError"])
            self.assertIn("16-bit PNG", result["content"][0]["text"])

    @requires_pillow
    def test_compare_malformed_png_keeps_server_alive(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "broken.png"
            Image.new("RGB", (1, 1)).save(path)
            png = path.read_bytes()
            # Insert an empty colour profile after the image data, just before IEND.
            profile = bytes(4) + b"iCCP" + zlib.crc32(b"iCCP").to_bytes(4, "big")
            path.write_bytes(png[:-12] + profile + png[-12:])
            result = self.tool("compare", {"a": str(path), "b": str(path)})
            self.assertTrue(result["isError"])
            self.assertIn("Cannot decode", result["content"][0]["text"])

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    @requires_pillow
    def test_image_pixels(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            # Give viewer-timeline a short edition without touching any existing video build.
            packages = "render_lab,mcp,godot_ssr,godot_ssr_narration"
            for package in packages.split(","):
                source = Path(__file__).resolve().parents[2] / "packages" / package
                shutil.copytree(source, Path(root) / "packages" / package, ignore=shutil.ignore_patterns("build"))
            env = dict(RENDER_LAB_ROOT=root, RENDER_LAB_PACKAGES=str(Path(root) / "built"),
                       RENDER_LAB_ONLY_PACKAGES=packages)
            timeline = Path(root) / "packages/godot_ssr_narration/build/timelines/en/timeline.json"
            timeline.parent.mkdir(parents=True)
            timeline.write_text(json.dumps({
                "fps": 10, "width": 640, "height": 360, "totalFrames": 10, "title": "Test", "engineLabel": "",
                "chapters": [{"number": 1, "title": "Test", "startFrame": 0, "endFrame": 10}],
                "beats": [{"id": "all", "chapter": 1, "kind": "3d", "startFrame": 0,
                           "frames": 10, "headline": "", "captions": []}],
                "keys": [{"frame": 0, "camera": {"yaw": -35}}, {"frame": 1, "camera": {"yaw": 35}}],
            }), encoding="utf-8")
            for page in ("title", "fields", "viewer", "viewer-timeline"):
                with self.subTest(page=page):
                    path = Path(root) / f"{page}.png"
                    direct = lab("--package", "godot_ssr", "home", "--snapshot", str(path),
                                 "--page", page, "--width", "960", "--height", "540", **env)
                    self.assertEqual(direct.returncode, 0, direct.stderr)
                    result = self.tool("snapshot", dict(page=page, package="godot_ssr",
                                                             width=960, height=540), **env)
                    self.assertFalse(result["isError"], result["content"][0])
                    metadata = json.loads(result["content"][0]["text"])
                    self.assertEqual(metadata["originals"], [metadata["path"]])
                    with Image.open(path) as expected, Image.open(BytesIO(base64.b64decode(
                            result["content"][1]["data"]))) as actual:
                        self.assertEqual(expected.size, actual.size)
                        self.assertTrue(expected.convert("RGBA").tobytes() == actual.convert("RGBA").tobytes())
            comparison = self.tool("compare", {
                "a": dict(page="title", package="godot_ssr", width=960, height=540),
                "b": str(Path(root) / "title.png"), "max_side": 128,
            }, **env)
            self.assertFalse(comparison["isError"], comparison["content"][0])
            self.assertEqual(json.loads(comparison["content"][0]["text"])["different_pixels"], 0)
            requested = [1, 0]
            direct = lab("--package", "godot_ssr", "render", "--timeline", str(timeline),
                         "--resolution", "320x180", "--snapshot", "0,1", "--snapshot-dir", root, **env)
            self.assertEqual(direct.returncode, 0, direct.stderr)
            references = {}
            for frame in requested:
                with Image.open(Path(root) / f"frame-{frame:06d}.png") as expected:
                    self.assertEqual(expected.size, (320, 180))
                    references[frame] = expected.convert("RGBA").tobytes()
            self.assertTrue(references[0] != references[1], "Swapped frames must be distinguishable")
            frames = self.tool("timeline_frames", dict(package="godot_ssr", timeline=str(timeline),
                                                             frames=requested, size="320x180"), **env)
            self.assertFalse(frames["isError"], frames["content"][0])
            info, *blocks = frames["content"]
            self.assertEqual(json.loads(info["text"])["frames"], requested)
            for frame, block in zip(requested, blocks, strict=True):
                with self.subTest(frame=frame):
                    with Image.open(BytesIO(base64.b64decode(block["data"]))) as actual:
                        self.assertEqual(actual.size, (320, 180))
                        self.assertTrue(actual.convert("RGBA").tobytes() == references[frame])
