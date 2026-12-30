"""End-to-end tests against the release binary. GPU and Pillow checks are optional."""

import base64
from io import BytesIO
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zlib

from packages.mcp.tools import mcp_utils as utils

try:
    from PIL import Image
except ImportError:
    Image = None

requires_pillow = unittest.skipIf(Image is None, "requires Pillow")

LAB = Path(__file__).resolve().parents[1] / "target/release/render-lab"
if os.name == "nt":
    LAB = LAB.with_suffix(".exe")


def lab(*args: str, lines: str = "", **env: str) -> subprocess.CompletedProcess[str]:
    settings = dict(os.environ, RENDER_LAB_PYTHON=sys.executable, RENDER_LAB_ONLY_PACKAGES="render_lab,mcp,godot_ssr")
    settings.update(env)
    return subprocess.run(
        [LAB, *args], env=settings, input=lines, capture_output=True,
        text=True, encoding="utf-8", timeout=90,
    )


class McpUtilities(unittest.TestCase):
    def test_registration(self) -> None:
        schema = utils.parameters(["page"], page={"type": "string"})
        tools = {}
        utils.add_tool(tools, "snapshot", "Draw a page", schema)
        self.assertFalse(tools["snapshot"]["inputSchema"]["additionalProperties"])
        with self.assertRaises(ValueError):
            utils.add_tool(tools, "snapshot", "Duplicate", {})

    @patch.dict(os.environ, RENDER_LAB_BIN="render-lab")
    def test_cli_errors(self) -> None:
        with patch("subprocess.run", side_effect=subprocess.TimeoutExpired("render-lab", 3)):
            with self.assertRaisesRegex(RuntimeError, "timed out after 3s"):
                utils.cli("--list", timeout=3)
        report = subprocess.CompletedProcess([], 1, b'{"passed":false}', b"failed")
        with patch("subprocess.run", return_value=report):
            result = utils.run_cli("graph", "--json", package="godot_ssr")
            self.assertEqual(result.returncode, 1)
            self.assertFalse(json.loads(result.stdout)["passed"])
            with self.assertRaisesRegex(RuntimeError, "exited with 1: failed"):
                utils.cli("--list")

    @patch.dict(os.environ, RENDER_LAB_BIN=str(LAB), RENDER_LAB_ONLY_PACKAGES="render_lab,mcp,godot_ssr")
    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    def test_standalone_snapshot(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            path = utils.snapshot(Path(root), "loading", "godot_ssr", width=320, height=180)
            data = path.read_bytes()
            self.assertEqual(int.from_bytes(data[16:20], "big"), 320)
            self.assertEqual(int.from_bytes(data[20:24], "big"), 180)
            block = utils.png_block(data)
            self.assertEqual(base64.b64decode(block["data"], validate=True), data)
            self.assertEqual(utils.png_block(block["data"]), block)

    def test_snapshot_rejects_side_effects(self) -> None:
        for page in ("select-download-install", "viewer-remote", "--help", 123):
            with self.assertRaises(ValueError):
                utils.snapshot(Path("."), page)

    def test_snapshot_dimensions(self) -> None:
        with tempfile.TemporaryDirectory() as root, patch.object(utils, "cli") as cli:
            for size in (63, 8193, True, 64.5):
                with self.assertRaises(ValueError):
                    utils.snapshot(Path(root), "loading", width=size)
                with self.assertRaises(ValueError):
                    utils.snapshot(Path(root), "loading", height=size)
            cli.assert_not_called()
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_failed_snapshot_removes_only_its_own_directory(self) -> None:
        def partial(*args: str, package: str | None = None) -> str:
            Path(args[2]).write_bytes(b"partial")
            raise RuntimeError("CLI failed")

        with tempfile.TemporaryDirectory() as root:
            kept = Path(root) / "previous"
            kept.mkdir()
            with patch.object(utils, "cli", side_effect=partial):
                with self.assertRaisesRegex(RuntimeError, "CLI failed"):
                    utils.snapshot(Path(root), "loading", width=64, height=8192)
            with patch.object(utils, "cli", return_value=""):
                with self.assertRaisesRegex(RuntimeError, "did not write"):
                    utils.snapshot(Path(root), "loading")
            self.assertEqual(list(Path(root).iterdir()), [kept])


class PackageTools(unittest.TestCase):
    def test_missing_runtime(self) -> None:
        env = {"RENDER_LAB_PYTHON": str(LAB.parent / "no-such-interpreter")}
        packages = json.loads(lab("packages", "--json", **env).stdout)
        package = next(p for p in packages if p["id"] == "mcp")
        self.assertEqual(package["status"], "active")
        tool, = package["tools"]
        self.assertFalse(tool["available"])
        self.assertIn("RENDER_LAB_PYTHON", tool["reason"])
        self.assertEqual(json.loads(lab("tools", "--json", **env).stdout), [tool])
        failed = lab("tool", "mcp", **env)
        self.assertNotEqual(failed.returncode, 0)
        self.assertEqual(failed.stdout, "")
        self.assertIn(tool["reason"], failed.stderr)

    def test_cook_and_run(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            output = Path(root) / "built"
            env = {"RENDER_LAB_ROOT": root, "RENDER_LAB_PACKAGES": str(output),
                   "RENDER_LAB_ONLY_PACKAGES": "example,second"}
            for name in ("example", "second"):
                package = Path(root) / "packages" / name
                (package / "tools").mkdir(parents=True)
                (package / "manifest.toml").write_text(
                    f'name = "{name}"\nauthor = "a"\nlicense = "MIT"\nexport = []\nimport.required = []\n'
                    '[[provides]]\ntype = "tool"\nkey = "echo"\nruntime = "python3"\n',
                    encoding="utf-8",
                )
                (package / "tools/echo.py").write_text(
                    'import os, sys\nfrom pathlib import Path\n'
                    'assert Path(os.environ["RENDER_LAB_PACKAGE_DIR"]) == Path(__file__).parent.parent\n'
                    'print(sys.argv[1], input())\nsys.exit(7)\n', encoding="utf-8",
                )
            listing = lab("tools", "--json", **env)
            self.assertEqual(len(json.loads(listing.stdout)), 2)
            self.assertIn("ambiguous", lab("tool", "echo", **env).stderr)
            # An atomic save can replace a hard-linked script without changing its size or timestamp.
            source = Path(root) / "packages/example/tools/echo.py"
            old = source.stat()
            replacement = source.with_suffix(".new")
            replacement.write_bytes(source.read_bytes().replace(b"exit(7)", b"exit(8)"))
            os.utime(replacement, ns=(old.st_atime_ns, old.st_mtime_ns))
            replacement.replace(source)
            recook = lab("cook", **env)
            self.assertEqual(recook.returncode, 0, recook.stderr)
            env["RENDER_LAB_ROOT"] = str(output)
            result = lab("tool", "example.echo", "--", "--a b", lines="你好\n", **env)
            self.assertEqual(result.returncode, 8, result.stderr)
            self.assertEqual(result.stdout, "--a b 你好\n")

    def test_custom_root_and_package_override_launch_a_package(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            built = Path(root) / "built"
            package = Path(root) / "packages" / "example"
            (package / "tools").mkdir(parents=True)
            (package / "manifest.toml").write_text(
                'name = "example"\nauthor = "a"\nlicense = "MIT"\nexport = []\nimport.required = []\n'
                '[[provides]]\ntype = "tool"\nkey = "where"\nruntime = "python3"\n',
                encoding="utf-8",
            )
            (package / "tools/where.py").write_text(
                'import os\n'
                'print(os.environ["RENDER_LAB_ROOT"])\n'
                'print(os.environ["RENDER_LAB_PACKAGE_DIR"])\n',
                encoding="utf-8",
            )
            setup = {"RENDER_LAB_ROOT": root, "RENDER_LAB_PACKAGES": str(built),
                     "RENDER_LAB_ONLY_PACKAGES": "example"}
            cook = lab("cook", **setup)
            self.assertEqual(cook.returncode, 0, cook.stderr)
            clean = {key: value for key, value in os.environ.items()
                     if key not in ("RENDER_LAB_ROOT", "RENDER_LAB_PACKAGES", "RENDER_LAB_ONLY_PACKAGES")}
            clean["RENDER_LAB_PACKAGES"] = str(built)
            clean["RENDER_LAB_PYTHON"] = sys.executable
            result = subprocess.run(
                [str(LAB), "--root", root, "tool", "example.where"],
                env=clean, capture_output=True, text=True, encoding="utf-8", timeout=90,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            root_line, package_line = result.stdout.splitlines()
            self.assertTrue(Path(root_line).samefile(root))
            self.assertTrue(Path(package_line).samefile(built / "example"))

    def test_single_install_prompt(self) -> None:
        for locale in ("en", "zh-CN"):
            result = lab("text", "mcp", "--locale", locale)
            self.assertEqual(result.returncode, 0, result.stderr)
            texts = json.loads(result.stdout)
            prompts = [key for key in texts if key.startswith("mcp-install")]
            self.assertEqual(prompts, ["mcp-install"])
            self.assertIn("Render Lab MCP", texts["mcp-install"])
            self.assertIn("stdio", texts["mcp-install"])

    def test_mcp_stdio(self) -> None:
        requests = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
                "clientInfo": {"name": "test", "version": "1"}, "capabilities": {}}},
            {"method": "notifications/initialized"},
            {"id": "list", "method": "tools/list"},
            {"id": 3, "method": "tools/call", "params": {"name": "session_investigations"}},
            {"id": 4, "method": "tools/call", "params": {"name": "session_camera_get"}},
            {"id": 5, "method": "tools/call", "params": {"name": "session_experiment"}},
            {"id": 6, "method": "ping"},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = lab("tool", "mcp", lines=lines)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], [1, "list", 3, 4, 5, 6])
        self.assertEqual(replies[0]["result"]["capabilities"], {"tools": {}})
        tools = {t["name"]: t for t in replies[1]["result"]["tools"]}
        for name in ("snapshot", "demo", "timeline_frames", "compare"):
            self.assertIn("max_side", tools[name]["inputSchema"]["properties"])
        self.assertEqual(tools["snapshot"]["inputSchema"]["required"], ["page"])
        for page in ("viewer:<demo>", "viewer-timeline@<frame>[+<frames>]", "viewer-performance"):
            self.assertIn(page, tools["snapshot"]["description"])
        self.assertIn("package", tools["session_open"]["inputSchema"]["required"])
        self.assertNotIn("format", tools["session_read"]["inputSchema"]["properties"])
        self.assertIn("godot_ssr", replies[2]["result"]["content"][0]["text"])
        self.assertTrue(replies[3]["result"]["isError"])
        self.assertIn("not-open", replies[3]["result"]["content"][0]["text"])
        self.assertEqual(replies[4]["error"]["code"], -32602)
        self.assertEqual(replies[5]["result"], {})

    def test_mcp_handles_bad_requests_without_closing(self) -> None:
        nested = "[" * 100_000 + "0" + "]" * 100_000
        lines = (
            'invalid json\n'
            '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n'
            '{"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"unknown"}}\n'
            '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
            '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"session_open"}}\n'
            '{"jsonrpc":"2.0","id":0,"method":"tools/call","params":{"name":"session_open","arguments":{"package":'
            + nested + '}}}\n'
            '{"jsonrpc":"2.0","id":4,"method":"tools/list"}\n'
        )
        result = lab("tool", "mcp", lines=lines)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(replies[0]["error"]["code"], -32700)
        self.assertEqual(replies[1]["error"]["code"], -32600)
        self.assertEqual(replies[2]["result"]["protocolVersion"], "2025-11-25")
        self.assertTrue(replies[3]["result"]["isError"])
        self.assertIn("missing-parameter", replies[3]["result"]["content"][0]["text"])
        self.assertEqual(replies[4]["error"]["code"], -32700)
        self.assertTrue(replies[5]["result"]["tools"])

    def test_mcp_does_not_negotiate_a_batch_only_version(self) -> None:
        lines = (
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}\n'
            '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
            '{"jsonrpc":"2.0","id":2,"method":"ping"}\n'
        )
        result = lab("tool", "mcp", lines=lines)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertNotEqual(replies[0]["result"]["protocolVersion"], "2025-03-26")
        self.assertIn(replies[0]["result"]["protocolVersion"], ("2025-11-25", "2025-06-18", "2024-11-05"))
        self.assertEqual(replies[1]["result"], {})

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    @requires_pillow
    def test_mcp_demo(self) -> None:
        requests = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
                "clientInfo": {"name": "test", "version": "1"}, "capabilities": {}}},
            {"method": "notifications/initialized"},
        ]
        for key, args in [
            ("open", {"package": "godot_ssr", "width": 640, "height": 360}),
            ("camera_get", {}), ("demo", {"package": "godot_ssr", "demo": "blur", "max_side": 256}),
            ("camera_get", {}), ("step", {"frames": 1}), ("read", {"maxSide": 256}),
        ]:
            name = key if key == "demo" else f"session_{key}"
            requests.append({"id": len(requests), "method": "tools/call",
                             "params": {"name": name, "arguments": args}})
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = lab("tool", "mcp.mcp", lines=lines)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], list(range(1, 8)))
        self.assertEqual(replies[2]["result"], replies[4]["result"])
        for reply in replies[1:]:
            self.assertFalse(reply["result"]["isError"], reply["result"]["content"][0])
        preview = base64.b64decode(replies[3]["result"]["content"][1]["data"])
        self.assertEqual(int.from_bytes(preview[16:20], "big"), 256)
        metadata, image = replies[-1]["result"]["content"]
        self.assertEqual(image["mimeType"], "image/png")
        png = base64.b64decode(image["data"], validate=True)
        self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
        self.assertEqual(int.from_bytes(png[16:20], "big"), 256)
        self.assertEqual(json.loads(metadata["text"])["width"], 256)

    def image_tool(self, name: str, args: utils.Object, **env: str) -> utils.Object:
        requests = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}},
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": {"name": name, "arguments": args}},
            {"id": 3, "method": "ping"},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = lab("tool", "mcp", lines=lines, **env)
        self.assertEqual(result.returncode, 0, result.stderr)
        _, reply, ping = map(json.loads, result.stdout.splitlines())
        self.assertEqual(ping, {"jsonrpc": "2.0", "id": 3, "result": {}})
        return reply["result"]

    def test_image_errors(self) -> None:
        for name, args, message in [
            ("snapshot", {"page": "title", "max_side": False}, "integer"),
            ("snapshot", {"page": "title", "width": 63}, "width"),
            ("snapshot", {"page": "viewer-remote"}, "local offscreen"),
            ("demo", {"package": "godot_ssr"}, "demo"),
            ("timeline_frames", {"package": "x", "timeline": "t", "frames": []}, "array"),
            ("compare", {"a": {"page": "title", "extra": 1}, "b": "b.png"}, "extra"),
            ("snapshot", {"page": "title", "package": "missing-investigation"}, "exited"),
        ]:
            with self.subTest(name=name):
                result = self.image_tool(name, args)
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
            blocked = self.image_tool("compare", {"a": {"page": "select-download-install"}, "b": str(b)})
            self.assertTrue(blocked["isError"])
            self.assertIn("local offscreen", blocked["content"][0]["text"])
            result = self.image_tool("compare", args)
            self.assertFalse(result["isError"], result["content"][0])
            info, _, _, diff = result["content"]
            self.assertEqual(json.loads(info["text"])["different_pixels"], 2)
            with Image.open(BytesIO(base64.b64decode(diff["data"]))) as pixels:
                self.assertEqual(pixels.getpixel((0, 0)), (255, 255, 255))
                self.assertEqual(pixels.getpixel((1, 0)), (10, 20, 30))
            preview = self.image_tool("compare", dict(args, max_side=2))
            self.assertEqual(json.loads(preview["content"][0]["text"])["different_pixels"], 2)
            for block in preview["content"][1:]:
                with Image.open(BytesIO(base64.b64decode(block["data"]))) as pixels:
                    self.assertEqual(pixels.size, (2, 1))
            # Change only the header's dimensions and checksum to exercise Pillow's size guard.
            png = bytearray(b.read_bytes())
            png[16:24] = (20000).to_bytes(4, "big") * 2
            png[29:33] = zlib.crc32(png[12:29]).to_bytes(4, "big")
            b.write_bytes(png)
            refused = self.image_tool("compare", args)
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
                    result = self.image_tool("compare", {"a": str(a), "b": str(b)})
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
            result = self.image_tool("compare", {"a": str(a), "b": str(b)})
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
            result = self.image_tool("compare", {"a": str(path), "b": str(path)})
            self.assertTrue(result["isError"])
            self.assertIn("Cannot decode", result["content"][0]["text"])

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    @requires_pillow
    def test_image_pixels(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            # Give viewer-timeline a short edition without touching any existing video build.
            packages = "render_lab,mcp,godot_ssr,godot_ssr_narration"
            for package in packages.split(","):
                source = Path(__file__).resolve().parents[1] / "packages" / package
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
                    result = self.image_tool("snapshot", dict(page=page, package="godot_ssr",
                                                             width=960, height=540), **env)
                    self.assertFalse(result["isError"], result["content"][0])
                    with Image.open(path) as expected, Image.open(BytesIO(base64.b64decode(
                            result["content"][1]["data"]))) as actual:
                        self.assertEqual(expected.size, actual.size)
                        self.assertTrue(expected.convert("RGBA").tobytes() == actual.convert("RGBA").tobytes())
            comparison = self.image_tool("compare", {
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
            frames = self.image_tool("timeline_frames", dict(package="godot_ssr", timeline=str(timeline),
                                                             frames=requested, size="320x180"), **env)
            self.assertFalse(frames["isError"], frames["content"][0])
            info, *blocks = frames["content"]
            self.assertEqual(json.loads(info["text"])["frames"], requested)
            for frame, block in zip(requested, blocks, strict=True):
                with self.subTest(frame=frame):
                    with Image.open(BytesIO(base64.b64decode(block["data"]))) as actual:
                        self.assertEqual(actual.size, (320, 180))
                        self.assertTrue(actual.convert("RGBA").tobytes() == references[frame])
