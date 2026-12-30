"""End-to-end tests against the release binary. No GPU or Python dependencies needed."""

import base64
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from typing import Any
from unittest.mock import patch
import zlib

from packages.mcp.tools import mcp as adapter
from packages.mcp.tools import mcp_utils as utils

LAB = Path(__file__).resolve().parents[1] / "target/release/render-lab"
if os.name == "nt":
    LAB = LAB.with_suffix(".exe")


def lab(*args: str, lines: str = "", timeout: int = 90, **env: str) -> subprocess.CompletedProcess[str]:
    settings = dict(os.environ, RENDER_LAB_PYTHON=sys.executable, RENDER_LAB_ONLY_PACKAGES="render_lab,mcp,godot_ssr")
    settings.update(env)
    return subprocess.run(
        [LAB, *args], env=settings, input=lines, capture_output=True,
        text=True, encoding="utf-8", timeout=timeout,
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
    def test_mcp_demo(self) -> None:
        requests = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25",
                "clientInfo": {"name": "test", "version": "1"}, "capabilities": {}}},
            {"method": "notifications/initialized"},
        ]
        for key, args in [
            ("open", {"package": "godot_ssr", "width": 640, "height": 360}),
            ("camera_get", {}), ("step", {"frames": 1}), ("read", {"maxSide": 256}),
        ]:
            requests.append({"id": key, "method": "tools/call",
                             "params": {"name": f"session_{key}", "arguments": args}})
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = lab("tool", "mcp.mcp", lines=lines)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], [1, "open", "camera_get", "step", "read"])
        for reply in replies[1:]:
            self.assertFalse(reply["result"]["isError"], reply["result"]["content"][0])
        metadata, image = replies[-1]["result"]["content"]
        self.assertEqual(image["mimeType"], "image/png")
        png = base64.b64decode(image["data"], validate=True)
        self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
        self.assertEqual(int.from_bytes(png[16:20], "big"), 256)
        self.assertEqual(json.loads(metadata["text"])["width"], 256)


# In the default 1600x900 snapshot pages, GPU timing readouts vary from run to run. The DAG and
# resources pages also pick the costliest pass to inspect, which can move the focus outline, the
# inspector inset, the footer, and the bottom dock. These regions hold only stable page content:
# the header, the scene area left of the inset, and a card's interior away from timing badges and
# selection borders.
STABLE_REGIONS: dict[str, tuple[tuple[int, int, int, int], ...]] = {
    "inspect": ((0, 0, 1490, 900), (1490, 0, 1600, 130), (1490, 390, 1600, 900)),
    "dag": ((0, 0, 1600, 140), (24, 70, 700, 725), (1372, 522, 1480, 580)),
    "graph_resources": ((0, 0, 1600, 140), (24, 70, 700, 725), (1008, 160, 1148, 296)),
}


def reply_json(result: dict[str, Any]) -> Any:
    return json.loads(result["content"][0]["text"])


def fake_png(width: int = 1600, height: int = 900) -> bytes:
    """Just the PNG signature and IHDR fields png_size reads."""
    return b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\rIHDR" + struct.pack(">II", width, height)


def decode_rgba(data: bytes) -> tuple[int, int, bytes]:
    """Decode the non-interlaced RGBA8 PNGs the lab writes, without a third-party image library."""
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise AssertionError("not a PNG")
    at = 8
    idat = bytearray()
    width = height = 0
    while at < len(data):
        length = int.from_bytes(data[at:at + 4], "big")
        kind = data[at + 4:at + 8]
        chunk = data[at + 8:at + 8 + length]
        at += 12 + length
        if kind == b"IHDR":
            width, height, depth, color, comp, filt, interlace = struct.unpack(">IIBBBBB", chunk)
            if (depth, color, comp, filt, interlace) != (8, 6, 0, 0, 0):
                raise AssertionError("expected a non-interlaced RGBA8 PNG")
        elif kind == b"IDAT":
            idat.extend(chunk)
        elif kind == b"IEND":
            break
    raw = zlib.decompress(bytes(idat))
    stride = width * 4
    out = bytearray(height * stride)
    previous = bytearray(stride)
    at = 0
    for y in range(height):
        filter_kind = raw[at]
        at += 1
        row = bytearray(raw[at:at + stride])
        at += stride
        if filter_kind == 1:
            for i in range(4, stride):
                row[i] = (row[i] + row[i - 4]) & 255
        elif filter_kind == 2:
            for i in range(stride):
                row[i] = (row[i] + previous[i]) & 255
        elif filter_kind == 3:
            for i in range(stride):
                left = row[i - 4] if i >= 4 else 0
                row[i] = (row[i] + ((left + previous[i]) >> 1)) & 255
        elif filter_kind == 4:
            for i in range(stride):
                a = row[i - 4] if i >= 4 else 0
                b = previous[i]
                c = previous[i - 4] if i >= 4 else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                row[i] = (row[i] + pred) & 255
        elif filter_kind != 0:
            raise AssertionError(f"unknown PNG filter {filter_kind}")
        out[y * stride:(y + 1) * stride] = row
        previous = row
    return width, height, bytes(out)


def region_pixels(width: int, pixels: bytes, box: tuple[int, int, int, int]) -> bytes:
    x0, y0, x1, y1 = box
    stride = width * 4
    return b"".join(pixels[y * stride + x0 * 4:y * stride + x1 * 4] for y in range(y0, y1))


class McpFrameGraphTools(unittest.TestCase):
    def test_standalone_tools_catalog_and_cli(self) -> None:
        graph = lab("--package", "godot_ssr", "graph", "--json")
        self.assertEqual(graph.returncode, 0, graph.stderr)
        expected_graph = json.loads(graph.stdout)
        requests: list[dict[str, Any]] = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}},
            {"method": "notifications/initialized"},
            {"id": "list", "method": "tools/list"},
            {"id": "graph", "method": "tools/call", "params": {
                "name": "frame_graph", "arguments": {"package": "godot_ssr"}}},
            {"id": "source", "method": "tools/call", "params": {
                "name": "pass_source", "arguments": {"package": "godot_ssr", "node": "composite"}}},
            {"id": "bad-package", "method": "tools/call", "params": {
                "name": "frame_graph", "arguments": {"package": "no-such-package"}}},
            {"id": "bad-node", "method": "tools/call", "params": {
                "name": "pass_source", "arguments": {"package": "godot_ssr", "node": "no-such-node"}}},
            {"id": "flag-node", "method": "tools/call", "params": {
                "name": "pass_source", "arguments": {"package": "godot_ssr", "node": "--help"}}},
            {"id": "missing", "method": "tools/call", "params": {
                "name": "inspect", "arguments": {"package": "godot_ssr", "node": "composite"}}},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **request}) + "\n" for request in requests)
        completed = lab("tool", "mcp", lines=lines)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        replies = {reply["id"]: reply for reply in (json.loads(line) for line in completed.stdout.splitlines())}
        tools = {tool["name"]: tool for tool in replies["list"]["result"]["tools"]}
        standalone = ("frame_graph", "inspect", "dag", "graph_resources", "pass_source", "performance")
        for name in standalone:
            self.assertIn(name, tools)
            properties = tools[name]["inputSchema"]["properties"]
            self.assertNotIn("ctx", properties)
            self.assertEqual(tools[name]["inputSchema"]["required"][0], "package")
        self.assertNotIn("resources", tools)
        self.assertEqual(tools["inspect"]["inputSchema"]["required"], ["package", "node", "resource"])
        params = tools["inspect"]["inputSchema"]["properties"]["params"]
        self.assertEqual([branch["type"] for branch in params["oneOf"]], ["object", "string"])
        values = params["oneOf"][0]["additionalProperties"]["oneOf"]
        self.assertEqual(values[1]["items"], {"type": "number"})
        self.assertEqual(values[1]["minItems"], 1)
        self.assertNotIn("godot_ssr", json.dumps({name: tools[name] for name in standalone}))
        self.assertIn("60 more frames", tools["performance"]["description"])
        self.assertEqual(reply_json(replies["graph"]["result"]), expected_graph)
        source = replies["source"]["result"]
        self.assertFalse(source["isError"])
        self.assertIn("fn compositeFS", source["content"][0]["text"])
        self.assertTrue(replies["bad-package"]["result"]["isError"])
        self.assertIn("no investigation in package", replies["bad-package"]["result"]["content"][0]["text"])
        self.assertTrue(replies["bad-node"]["result"]["isError"])
        self.assertIn("no frame-graph node", replies["bad-node"]["result"]["content"][0]["text"])
        self.assertTrue(replies["flag-node"]["result"]["isError"])
        self.assertIn("no frame-graph node", replies["flag-node"]["result"]["content"][0]["text"])
        self.assertNotIn("Usage:", replies["flag-node"]["result"]["content"][0]["text"])
        self.assertTrue(replies["missing"]["result"]["isError"])
        self.assertIn("`resource` must be a non-empty string", replies["missing"]["result"]["content"][0]["text"])

    def test_standalone_reports_with_stubs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            finding = subprocess.CompletedProcess([], 1, b'{"nodes": [], "errors": ["finding"]}', b"Error: 1 problem")
            with patch.object(adapter.utils, "run_cli", return_value=finding) as run_cli:
                result = adapter.standalone(root, "frame_graph", {"package": "pkg"})
                self.assertFalse(result["isError"])
                self.assertEqual(reply_json(result), {"nodes": [], "errors": ["finding"]})
                self.assertEqual(run_cli.call_args.args, ("graph", "--json"))
                self.assertEqual(run_cli.call_args.kwargs["package"], "pkg")
            failed = subprocess.CompletedProcess([], 2, b"", b"Error: no investigation in package `bad`\n")
            with patch.object(adapter.utils, "run_cli", return_value=failed):
                result = adapter.standalone(root, "frame_graph", {"package": "bad"})
                self.assertTrue(result["isError"])
                self.assertIn("exited with 2", result["content"][0]["text"])
                self.assertIn("no investigation in package", result["content"][0]["text"])
            with patch.object(adapter.utils, "run_cli", return_value=subprocess.CompletedProcess([], 0, b"no json", b"")):
                result = adapter.standalone(root, "frame_graph", {"package": "pkg"})
                self.assertTrue(result["isError"])
                self.assertIn("did not print JSON", result["content"][0]["text"])
            with patch.object(adapter.utils, "cli", return_value="fn pass() {}\n") as cli:
                result = adapter.standalone(root, "pass_source", {"package": "pkg", "node": "--help"})
                self.assertFalse(result["isError"])
                self.assertEqual(result["content"][0]["text"], "fn pass() {}\n")
                self.assertEqual(cli.call_args.args, ("pass-source", "--", "--help"))
                self.assertEqual(cli.call_args.kwargs["package"], "pkg")
            with patch.object(adapter.utils, "cli", return_value='{"timestamps": false, "passes": []}') as cli:
                result = adapter.standalone(root, "performance", {"package": "pkg", "demo": "room"})
                self.assertEqual(reply_json(result)["passes"], [])
                self.assertEqual(cli.call_args.args, ("performance", "--json", "--demo", "room"))
                result = adapter.standalone(root, "performance", {"package": "pkg"})
                self.assertEqual(cli.call_args.args, ("performance", "--json"))

    def test_standalone_image_pages_with_stubs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            calls: list[tuple[Path, str, str | None]] = []

            def fake_snapshot(root_arg: Path, page: str, package: str | None = None) -> Path:
                calls.append((root_arg, page, package))
                path = root_arg / f"snapshot-{len(calls)}.png"
                path.write_bytes(fake_png())
                return path

            with patch.object(adapter.utils, "snapshot", side_effect=fake_snapshot):
                inspect = adapter.standalone(root, "inspect", {
                    "package": "pkg", "node": "blur", "resource": "blurred",
                    "show": "depth", "params": {"range": [0, 1], "word": 2},
                })
                self.assertFalse(inspect["isError"])
                metadata = reply_json(inspect)
                self.assertEqual(metadata["page"], "viewer-inspect:blur.blurred/depth?range=0,1&word=2")
                self.assertEqual((metadata["width"], metadata["height"]), (1600, 900))
                self.assertEqual(metadata["show"], "depth")
                self.assertEqual(inspect["content"][1]["mimeType"], "image/png")
                self.assertEqual(base64.b64decode(inspect["content"][1]["data"]), fake_png())
                self.assertEqual(calls[-1], (root, metadata["page"], "pkg"))
                query = adapter.standalone(root, "inspect", {
                    "package": "pkg", "node": "blur", "resource": "blurred", "params": "?exposure=0",
                })
                self.assertEqual(reply_json(query)["page"], "viewer-inspect:blur.blurred?exposure=0")
                dag = adapter.standalone(root, "dag", {
                    "package": "pkg", "demo": "room", "nodes": ["a", "b"],
                })
                self.assertEqual(reply_json(dag)["page"], "viewer-dag:room@a,b")
                self.assertEqual(reply_json(dag)["nodes"], ["a", "b"])
                resources = adapter.standalone(root, "graph_resources", {"package": "pkg"})
                self.assertEqual(reply_json(resources)["page"], "viewer-resources")
                before = len(calls)
                bad = adapter.standalone(root, "inspect", {
                    "package": "pkg", "node": "blur", "resource": "blurred", "params": {"range": []},
                })
                self.assertTrue(bad["isError"])
                self.assertIn("number or a list of numbers", bad["content"][0]["text"])
                self.assertEqual(len(calls), before)

    def test_pass_source_program_entries(self) -> None:
        env = {"RENDER_LAB_ONLY_PACKAGES": "render_lab,mcp,paper_restir,godot_voxelgi,godot_sdfgi"}
        compute = lab("--package", "paper_restir", "pass-source", "--json", "restirCandidates", **env)
        self.assertEqual(compute.returncode, 0, compute.stderr)
        self.assertEqual(json.loads(compute.stdout)["entries"], ["restirCandidatesCS"])
        raster = lab("--package", "godot_sdfgi", "pass-source", "--json", "sdfgiVoxelize", **env)
        self.assertEqual(raster.returncode, 0, raster.stderr)
        self.assertEqual(json.loads(raster.stdout)["entries"], ["sdfgiVoxelizeVS", "sdfgiVoxelizeFS"])

    def test_pass_source_draw_entries(self) -> None:
        overlay = lab("--package", "godot_ssr", "pass-source", "--json", "overlay")
        self.assertEqual(overlay.returncode, 0, overlay.stderr)
        self.assertEqual(
            json.loads(overlay.stdout)["entries"],
            ["ghostVS", "ghostFS", "segmentVS", "boxVS", "lineFS", "pointVS", "pointFS", "cuboidVS", "cuboidFS"],
        )
        forward = lab("--package", "godot_ssr", "pass-source", "--json", "ssrForwardFS")
        self.assertEqual(forward.returncode, 0, forward.stderr)
        self.assertEqual(
            json.loads(forward.stdout)["entries"],
            ["fullscreenVS", "skyFS", "sceneVS", "ssrForwardFS"],
        )

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    def test_mcp_graph_inspection_gpu(self) -> None:
        requests: list[dict[str, Any]] = [
            {"id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25"}},
            {"method": "notifications/initialized"},
            {"id": "open", "method": "tools/call", "params": {
                "name": "session_open", "arguments": {"package": "godot_ssr", "width": 640, "height": 360}}},
            {"id": "camera-set", "method": "tools/call", "params": {
                "name": "session_camera_set", "arguments": {"main": {"yaw": 0.0}}}},
            {"id": "camera-before", "method": "tools/call", "params": {"name": "session_camera_get"}},
            {"id": "values-before", "method": "tools/call", "params": {"name": "session_values_list"}},
            {"id": "inspect", "method": "tools/call", "params": {"name": "inspect", "arguments": {
                "package": "godot_ssr", "node": "composite", "resource": "hdr", "show": "color",
                "params": {"exposure": 0}}}},
            {"id": "dag", "method": "tools/call", "params": {"name": "dag", "arguments": {
                "package": "godot_ssr", "demo": "room", "nodes": ["composite"]}}},
            {"id": "graph_resources", "method": "tools/call", "params": {
                "name": "graph_resources", "arguments": {"package": "godot_ssr"}}},
            {"id": "performance", "method": "tools/call", "params": {
                "name": "performance", "arguments": {"package": "godot_ssr"}}},
            {"id": "camera-after", "method": "tools/call", "params": {"name": "session_camera_get"}},
            {"id": "values-after", "method": "tools/call", "params": {"name": "session_values_list"}},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **request}) + "\n" for request in requests)
        completed = lab("tool", "mcp", lines=lines, timeout=300)
        self.assertEqual(completed.returncode, 0, completed.stderr)
        replies = {reply["id"]: reply for reply in (json.loads(line) for line in completed.stdout.splitlines())}
        self.assertEqual(
            replies["camera-before"]["result"]["content"][0]["text"],
            replies["camera-after"]["result"]["content"][0]["text"],
        )
        self.assertEqual(
            replies["values-before"]["result"]["content"][0]["text"],
            replies["values-after"]["result"]["content"][0]["text"],
        )
        pages = {
            "inspect": "viewer-inspect:composite.hdr/color?exposure=0",
            "dag": "viewer-dag:room@composite",
            "graph_resources": "viewer-resources",
        }
        expected: dict[str, dict[str, Any]] = {
            "inspect": {"page": pages["inspect"], "package": "godot_ssr", "node": "composite",
                        "resource": "hdr", "show": "color", "params": {"exposure": 0}},
            "dag": {"page": pages["dag"], "package": "godot_ssr", "demo": "room", "nodes": ["composite"]},
            "graph_resources": {"page": pages["graph_resources"], "package": "godot_ssr"},
        }
        with tempfile.TemporaryDirectory() as root:
            for key, page in pages.items():
                reply = replies[key]["result"]
                self.assertFalse(reply["isError"], reply["content"][0])
                metadata_text, image = reply["content"]
                metadata = json.loads(metadata_text["text"])
                for field, value in expected[key].items():
                    self.assertEqual(metadata.get(field), value, f"{key}: metadata `{field}`")
                png = base64.b64decode(image["data"], validate=True)
                self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
                width, height, pixels = decode_rgba(png)
                self.assertEqual((metadata["width"], metadata["height"]), (width, height))
                self.assertEqual((width, height), (1600, 900))
                direct = Path(root) / f"{key}.png"
                rendered = lab("--package", "godot_ssr", "home", "--snapshot", str(direct), "--page", page)
                self.assertEqual(rendered.returncode, 0, rendered.stderr)
                cli_width, cli_height, cli_pixels = decode_rgba(direct.read_bytes())
                self.assertEqual((cli_width, cli_height), (width, height))
                for box in STABLE_REGIONS[key]:
                    self.assertEqual(
                        region_pixels(width, pixels, box), region_pixels(width, cli_pixels, box),
                        f"{key}: decoded pixels differ in stable region {box}",
                    )
        performance = replies["performance"]["result"]
        self.assertFalse(performance["isError"], performance["content"][0])
        perf = reply_json(performance)
        self.assertEqual(sorted(perf), ["framesMs", "gpu", "passes", "timestamps", "totalsMs"])
        self.assertIsInstance(perf["passes"], list)
