"""End-to-end tests against the release binary. No GPU or Python dependencies needed."""

import base64
import importlib.util
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import types
from typing import Any
import unittest
from unittest import mock
import zlib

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


MCP = Path(__file__).resolve().parents[1] / "packages/mcp/tools/mcp.py"


def load_mcp() -> types.ModuleType:
    spec = importlib.util.spec_from_file_location("render_lab_mcp", MCP)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def reply_json(result: dict[str, Any]) -> Any:
    return json.loads(result["content"][0]["text"])


def png_dimensions(data: bytes) -> tuple[int, int]:
    width, height = struct.unpack(">II", data[16:24])
    return width, height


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


class FakeCli:
    """Records the CLI command a standalone MCP tool asks for, without drawing a frame."""

    def __init__(self) -> None:
        self.calls: list[tuple[str, Any, str | None]] = []

    def json(self, args: list[str], package: str | None = None, allow_error_json: bool = False) -> Any:
        self.calls.append(("json", (args, allow_error_json), package))
        if args == ["graph", "--json"]:
            return {"nodes": [], "errors": ["a finding"]}
        return {"timestamps": False, "passes": []}

    def text(self, args: list[str], package: str | None = None) -> str:
        self.calls.append(("text", args, package))
        return "fn pass() {}\n"

    def snapshot(self, package: str, page: str, name: str) -> tuple[dict[str, Any], bytes]:
        self.calls.append(("snapshot", page, package))
        return {"page": page, "width": 1, "height": 1, "path": "image.png"}, b"png"


class McpStandaloneTools(unittest.TestCase):
    def test_standalone_tools_are_generic_and_run(self) -> None:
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

    def test_standalone_tool_pages_and_arguments(self) -> None:
        mcp = load_mcp()
        cli = FakeCli()
        server = object.__new__(mcp.Server)
        server.cli = cli
        graph = server.call_standalone("frame_graph", {"package": "pkg"})
        self.assertEqual(reply_json(graph), {"nodes": [], "errors": ["a finding"]})
        self.assertEqual(cli.calls[-1], ("json", (["graph", "--json"], True), "pkg"))
        source = server.call_standalone("pass_source", {"package": "pkg", "node": "pass"})
        self.assertEqual(source["content"][0]["text"], "fn pass() {}\n")
        self.assertEqual(cli.calls[-1], ("text", ["pass-source", "--", "pass"], "pkg"))
        performance = server.call_standalone("performance", {"package": "pkg", "demo": "room"})
        self.assertEqual(reply_json(performance)["passes"], [])
        self.assertEqual(cli.calls[-1], ("json", (["performance", "--json", "--demo", "room"], False), "pkg"))
        inspect = server.call_standalone("inspect", {
            "package": "pkg", "node": "blur", "resource": "blurred",
            "show": "depth", "params": {"range": [0, 1], "word": 2},
        })
        self.assertFalse(inspect["isError"])
        self.assertEqual(inspect["content"][1]["type"], "image")
        self.assertEqual(cli.calls[-1], ("snapshot", "viewer-inspect:blur.blurred/depth?range=0,1&word=2", "pkg"))
        self.assertEqual(reply_json(inspect)["node"], "blur")
        dag = server.call_standalone("dag", {"package": "pkg", "demo": "room", "nodes": ["a", "b"]})
        self.assertEqual(cli.calls[-1], ("snapshot", "viewer-dag:room@a,b", "pkg"))
        self.assertFalse(dag["isError"])
        resources = server.call_standalone("graph_resources", {"package": "pkg"})
        self.assertEqual(cli.calls[-1], ("snapshot", "viewer-resources", "pkg"))
        self.assertFalse(resources["isError"])
        bad = server.call_standalone("inspect", {
            "package": "pkg", "node": "blur", "resource": "blurred", "params": {"range": "bad"},
        })
        self.assertTrue(bad["isError"])
        self.assertEqual(reply_json(bad)["error"]["kind"], "arguments")

    def test_cli_reports_failures_and_timeouts(self) -> None:
        mcp = load_mcp()
        cli = object.__new__(mcp.Cli)
        cli.binary = "render-lab"
        cli.timeout = 12.0
        finding = subprocess.CompletedProcess(["render-lab"], 1, '{"errors":["bad"]}', "Error: 1 problem")
        with mock.patch("subprocess.run", return_value=finding):
            self.assertEqual(cli.json(["graph", "--json"], "pkg", allow_error_json=True), {"errors": ["bad"]})
        failed = subprocess.CompletedProcess(["render-lab"], 2, "", "Error: no frame-graph node `x`\n")
        with mock.patch("subprocess.run", return_value=failed):
            with self.assertRaises(mcp.ToolFailure) as caught:
                cli.json(["pass-source", "x"], "pkg")
        error = caught.exception.payload()["error"]
        self.assertEqual(error["kind"], "cli-exit")
        self.assertEqual(error["status"], 2)
        self.assertIn("no frame-graph node", error["stderr"])
        timeout = subprocess.TimeoutExpired(["render-lab"], 12.0, output=b"", stderr=b"still drawing")
        with mock.patch("subprocess.run", side_effect=timeout):
            with self.assertRaises(mcp.ToolFailure) as caught:
                cli.run(["home"])
        error = caught.exception.payload()["error"]
        self.assertEqual(error["kind"], "timeout")
        self.assertIsNone(error["status"])
        self.assertIn("timed out", error["message"])
        self.assertIn("still drawing", error["stderr"])
        with tempfile.TemporaryDirectory() as output:
            cli.output_dir = output
            with mock.patch("subprocess.run", return_value=failed):
                with self.assertRaises(mcp.ToolFailure):
                    cli.snapshot("pkg", "viewer-dag", "dag")
            self.assertEqual(list(Path(output).iterdir()), [])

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
