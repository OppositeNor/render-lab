"""End-to-end and registry tests for the frame graph and inspection tools."""

import base64
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
from typing import Any
import unittest
from unittest.mock import patch
import zlib

from packages.mcp.tools.features import Object, Registry, graph, utils
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab

# In the default 1600x900 snapshot pages, GPU timing readouts vary from run to run. The DAG and
# resources pages also pick the costliest pass to inspect, which can move the focus outline, the
# inspector inset, the footer, and the bottom dock. These regions hold only stable page content:
# the header, the scene area left of the inset, and a card's interior away from timing badges and
# selection borders.
STABLE_REGIONS: dict[str, tuple[tuple[int, int, int, int], ...]] = {
    # Inspect shows timings both in the right-hand list and beside GPU time in the bottom dock.
    "inspect": (
        (0, 0, 1490, 740), (0, 740, 110, 759), (180, 740, 1490, 759), (0, 759, 1490, 900),
        (1490, 0, 1600, 130), (1490, 390, 1600, 900),
    ),
    "dag": ((0, 0, 1600, 140), (24, 70, 700, 725), (1372, 522, 1480, 580)),
    "graph_resources": ((0, 0, 1600, 140), (24, 70, 700, 725), (1008, 160, 1148, 296)),
}


def reply_json(result: Object) -> Any:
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


class GraphRegistry(unittest.TestCase):
    def setUp(self) -> None:
        self.registry = Registry([], env={"RENDER_LAB_BIN": "render-lab", "RENDER_LAB_TEST": "1"})
        graph.register(self.registry)

    def test_registration(self) -> None:
        expected = {
            "frame_graph": False,
            "inspect": True,
            "dag": True,
            "graph_resources": True,
            "pass_source": False,
            "performance": True,
        }
        self.assertEqual(set(self.registry.tools), set(expected))
        for name, gpu in expected.items():
            route = self.registry.routes[name]
            self.assertEqual(route.gpu, gpu)
            self.assertIsNotNone(route.handler)
            self.assertIsNone(route.method)
            self.assertEqual(self.registry.tools[name]["inputSchema"]["required"][0], "package")
        inspect = self.registry.tools["inspect"]["inputSchema"]
        self.assertEqual(inspect["required"], ["package", "node", "resource"])
        params = inspect["properties"]["params"]
        self.assertEqual([branch["type"] for branch in params["oneOf"]], ["object", "string"])
        values = params["oneOf"][0]["additionalProperties"]["oneOf"]
        self.assertEqual(values[1]["items"], {"type": "number"})
        self.assertEqual(values[1]["minItems"], 1)
        self.assertEqual(self.registry.tools["dag"]["inputSchema"]["properties"]["nodes"]["items"]["minLength"], 1)
        self.assertNotIn("godot_ssr", json.dumps(self.registry.tools))
        performance = self.registry.tools["performance"]["description"]
        self.assertIn("16 frames", performance)
        self.assertIn("60 more frames", performance)
        self.assertIn("latest 30", performance)

    def test_frame_graph_preserves_findings(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            finding = subprocess.CompletedProcess(
                [], 1, b'{"nodes": [], "errors": ["finding"]}', b"Error: 1 problem")
            with patch.object(utils, "run_cli", return_value=finding) as run_cli:
                result = self.registry.invoke("frame_graph", {"package": "pkg"}, root)
                self.assertFalse(result["isError"])
                self.assertEqual(reply_json(result), {"nodes": [], "errors": ["finding"]})
                self.assertEqual(run_cli.call_args.args, ("graph", "--json"))
                self.assertEqual(run_cli.call_args.kwargs["package"], "pkg")
                self.assertEqual(run_cli.call_args.kwargs["env"], self.registry.env)
                self.assertEqual(run_cli.call_args.kwargs["timeout"], graph.CLI_TIMEOUT)
            failed = subprocess.CompletedProcess([], 2, b"", b"Error: no investigation in package `bad`\n")
            with patch.object(utils, "run_cli", return_value=failed):
                result = self.registry.invoke("frame_graph", {"package": "bad"}, root)
                self.assertTrue(result["isError"])
                self.assertIn("exited with 2", result["content"][0]["text"])
                self.assertIn("no investigation in package", result["content"][0]["text"])
            with patch.object(utils, "run_cli", return_value=subprocess.CompletedProcess([], 0, b"no json", b"")):
                result = self.registry.invoke("frame_graph", {"package": "pkg"}, root)
                self.assertTrue(result["isError"])
                self.assertIn("did not print JSON", result["content"][0]["text"])

    def test_pass_source_and_performance_commands(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with patch.object(utils, "cli", return_value="fn pass() {}\n") as cli:
                result = self.registry.invoke("pass_source", {"package": "pkg", "node": "--help"}, root)
                self.assertFalse(result["isError"])
                self.assertEqual(result["content"][0]["text"], "fn pass() {}\n")
                self.assertEqual(cli.call_args.args, ("pass-source", "--", "--help"))
                self.assertEqual(cli.call_args.kwargs["package"], "pkg")
                self.assertEqual(cli.call_args.kwargs["env"], self.registry.env)
            with patch.object(utils, "cli", return_value='{"timestamps": false, "passes": []}') as cli:
                result = self.registry.invoke("performance", {"package": "pkg", "demo": "room"}, root)
                self.assertFalse(result["isError"])
                self.assertEqual(reply_json(result)["passes"], [])
                self.assertEqual(cli.call_args.args, ("performance", "--json", "--demo", "room"))
                self.assertEqual(cli.call_args.kwargs["package"], "pkg")
                result = self.registry.invoke("performance", {"package": "pkg"}, root)
                self.assertFalse(result["isError"])
                self.assertEqual(cli.call_args.args, ("performance", "--json"))
            with patch.object(utils, "cli", side_effect=RuntimeError("CLI failed")):
                result = self.registry.invoke("pass_source", {"package": "pkg", "node": "n"}, root)
                self.assertTrue(result["isError"])
                self.assertIn("CLI failed", result["content"][0]["text"])

    def test_schema_rejects_bad_arguments(self) -> None:
        with tempfile.TemporaryDirectory() as directory, patch.object(utils, "cli") as cli, \
                patch.object(utils, "snapshot") as snapshot, patch.object(utils, "run_cli") as run_cli:
            cases = [
                ("frame_graph", {}, "Missing frame_graph.package"),
                ("frame_graph", {"package": "pkg", "extra": 1}, "Unknown frame_graph.extra"),
                ("inspect", {"package": "pkg", "node": "blur"}, "Missing inspect.resource"),
                ("inspect", {"package": "pkg", "node": "blur", "resource": "blurred", "params": {"range": []}},
                 "Too few items in array inspect.params.range"),
                ("inspect", {"package": "pkg", "node": "blur", "resource": "blurred",
                             "params": {"range": [False]}}, "Expected number for inspect.params.range[0]"),
                ("performance", {"package": "pkg", "demo": ""}, "String too short for performance.demo"),
                ("dag", {"package": "pkg", "nodes": [1]}, "Expected string for dag.nodes[0]"),
            ]
            for name, args, message in cases:
                with self.subTest(name=name, args=args):
                    result = self.registry.invoke(name, args, Path(directory))
                    self.assertTrue(result["isError"])
                    self.assertIn(message, result["content"][0]["text"])
            cli.assert_not_called()
            snapshot.assert_not_called()
            run_cli.assert_not_called()

    def test_inspect_image_with_stubs(self) -> None:
        with tempfile.TemporaryDirectory() as directory, patch.object(utils, "snapshot") as snapshot:
            root = Path(directory)
            produced: list[tuple[Path, str, str | None, dict[str, Any]]] = []

            def fake_snapshot(where: Path, page: str, package: str | None = None, **kwargs: Any) -> Path:
                path = Path(where) / f"snapshot-{len(produced) + 1}.png"
                path.write_bytes(fake_png())
                produced.append((Path(where), page, package, kwargs))
                return path

            snapshot.side_effect = fake_snapshot
            result = self.registry.invoke("inspect", {
                "package": "pkg", "node": "blur", "resource": "blurred",
                "show": "depth", "params": {"range": [0, 1], "word": 2},
            }, root)
            self.assertFalse(result["isError"], result["content"][0])
            metadata = reply_json(result)
            where, page, package, kwargs = produced[-1]
            self.assertEqual(page, "viewer-inspect:blur.blurred/depth?range=0,1&word=2")
            self.assertEqual(metadata["page"], page)
            self.assertEqual(metadata["package"], "pkg")
            self.assertEqual((metadata["node"], metadata["resource"], metadata["show"]),
                             ("blur", "blurred", "depth"))
            self.assertEqual(metadata["params"], {"range": [0, 1], "word": 2})
            self.assertEqual((metadata["width"], metadata["height"]), (1600, 900))
            self.assertEqual(metadata["originals"], [str(where / "snapshot-1.png")])
            self.assertEqual(package, "pkg")
            self.assertIsNone(kwargs["width"])
            self.assertIsNone(kwargs["height"])
            self.assertEqual(kwargs["env"], self.registry.env)
            self.assertEqual(result["content"][1]["mimeType"], "image/png")
            self.assertEqual(base64.b64decode(result["content"][1]["data"]), fake_png())
            query = self.registry.invoke("inspect", {
                "package": "pkg", "node": "blur", "resource": "blurred", "params": "?exposure=0",
            }, root)
            self.assertFalse(query["isError"], query["content"][0])
            self.assertEqual(reply_json(query)["page"], "viewer-inspect:blur.blurred?exposure=0")
            self.assertNotEqual(produced[0][0], produced[1][0])
            self.assertNotEqual(reply_json(query)["originals"], metadata["originals"])

    def test_dag_and_resource_images_with_stubs(self) -> None:
        with tempfile.TemporaryDirectory() as directory, patch.object(utils, "snapshot") as snapshot:
            root = Path(directory)
            produced: list[tuple[Path, str, str | None, dict[str, Any]]] = []

            def fake_snapshot(where: Path, page: str, package: str | None = None, **kwargs: Any) -> Path:
                path = Path(where) / f"snapshot-{len(produced) + 1}.png"
                path.write_bytes(fake_png())
                produced.append((Path(where), page, package, kwargs))
                return path

            snapshot.side_effect = fake_snapshot
            dag = self.registry.invoke("dag", {"package": "pkg", "demo": "room", "nodes": ["a", "b"]}, root)
            self.assertFalse(dag["isError"], dag["content"][0])
            metadata = reply_json(dag)
            self.assertEqual(metadata["page"], "viewer-dag:room@a,b")
            self.assertEqual(metadata["demo"], "room")
            self.assertEqual(metadata["nodes"], ["a", "b"])
            self.assertEqual(metadata["originals"], [str(produced[0][0] / "snapshot-1.png")])
            self.assertEqual(produced[0][1], "viewer-dag:room@a,b")
            resources = self.registry.invoke("graph_resources", {"package": "pkg"}, root)
            self.assertFalse(resources["isError"], resources["content"][0])
            self.assertEqual(reply_json(resources)["page"], "viewer-resources")
            self.assertEqual(produced[1][1], "viewer-resources")
            self.assertEqual(produced[1][2], "pkg")
            self.assertEqual(produced[1][3]["env"], self.registry.env)

    def test_handler_checks_names(self) -> None:
        with tempfile.TemporaryDirectory() as directory, patch.object(utils, "snapshot") as snapshot, \
                patch.object(utils, "cli") as cli, patch.object(utils, "run_cli") as run_cli:
            cases = [
                ("frame_graph", {"package": " "}, "must not be blank"),
                ("pass_source", {"package": "pkg", "node": " "}, "must not be blank"),
                ("inspect", {"package": "pkg", "node": "blur", "resource": " "}, "must not be blank"),
                ("inspect", {"package": "pkg", "node": "a:b", "resource": "blurred"}, "`node` cannot contain"),
                ("inspect", {"package": "pkg", "node": "blur", "resource": "blurred", "show": "a/b"},
                 "`show` cannot contain"),
                ("dag", {"package": "pkg", "demo": "room?x"}, "`demo` cannot contain"),
                ("dag", {"package": "pkg", "nodes": ["a,b"]}, "node name cannot contain"),
                ("graph_resources", {"package": "pkg", "nodes": [" "]}, "non-empty strings"),
                ("performance", {"package": "pkg", "demo": " "}, "must not be blank"),
            ]
            for name, args, message in cases:
                with self.subTest(name=name, args=args):
                    result = self.registry.invoke(name, args, Path(directory))
                    self.assertTrue(result["isError"])
                    self.assertIn(message, result["content"][0]["text"])
            snapshot.assert_not_called()
            cli.assert_not_called()
            run_cli.assert_not_called()


class PassSourceEntries(unittest.TestCase):
    def test_program_entries(self) -> None:
        env = {"RENDER_LAB_ONLY_PACKAGES": "render_lab,mcp,paper_restir,godot_voxelgi,godot_sdfgi"}
        compute = lab("--package", "paper_restir", "pass-source", "--json", "restirCandidates", **env)
        self.assertEqual(compute.returncode, 0, compute.stderr)
        self.assertEqual(json.loads(compute.stdout)["entries"], ["restirCandidatesCS"])
        raster = lab("--package", "godot_sdfgi", "pass-source", "--json", "sdfgiVoxelize", **env)
        self.assertEqual(raster.returncode, 0, raster.stderr)
        self.assertEqual(json.loads(raster.stdout)["entries"], ["sdfgiVoxelizeVS", "sdfgiVoxelizeFS"])

    def test_draw_entries(self) -> None:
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


class GraphTools(McpTestCase):
    def test_tool_catalog(self) -> None:
        tools = self.tools()
        standalone = ("frame_graph", "inspect", "dag", "graph_resources", "pass_source", "performance")
        for name in standalone:
            self.assertIn(name, tools)
            schema = tools[name]["inputSchema"]
            self.assertNotIn("ctx", schema["properties"])
            self.assertEqual(schema["required"][0], "package")
        inspect = tools["inspect"]["inputSchema"]
        self.assertEqual(inspect["required"], ["package", "node", "resource"])
        params = inspect["properties"]["params"]
        self.assertEqual([branch["type"] for branch in params["oneOf"]], ["object", "string"])
        values = params["oneOf"][0]["additionalProperties"]["oneOf"]
        self.assertEqual(values[1]["items"], {"type": "number"})
        self.assertEqual(values[1]["minItems"], 1)
        self.assertNotIn("godot_ssr", json.dumps({name: tools[name] for name in standalone}))
        self.assertIn("60 more frames", tools["performance"]["description"])

    def test_cli_backed_tools(self) -> None:
        graph = lab("--package", "godot_ssr", "graph", "--json")
        self.assertEqual(graph.returncode, 0, graph.stderr)
        expected_graph = json.loads(graph.stdout)
        requests = [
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
            {"id": "bad-params", "method": "tools/call", "params": {
                "name": "inspect", "arguments": {
                    "package": "godot_ssr", "node": "composite", "resource": "hdr",
                    "params": {"range": []}}}},
        ]
        replies = {reply["id"]: reply["result"] for reply in self.exchange(requests)}
        self.assertEqual(reply_json(replies["graph"]), expected_graph)
        source = replies["source"]
        self.assertFalse(source["isError"])
        self.assertIn("fn compositeFS", source["content"][0]["text"])
        for key, message in [
            ("bad-package", "no-such-package"),
            ("bad-node", "no frame-graph node"),
            ("flag-node", "no frame-graph node"),
            ("missing", "Missing inspect.resource"),
            ("bad-params", "Too few items in array inspect.params.range"),
        ]:
            with self.subTest(key=key):
                self.assertTrue(replies[key]["isError"])
                self.assertIn(message, replies[key]["content"][0]["text"])
        self.assertNotIn("Usage:", replies["flag-node"]["content"][0]["text"])


class GraphGpuTests(McpTestCase):
    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    def test_mcp_graph_inspection_gpu(self) -> None:
        calls = [
            ("open", "session_open", {"package": "godot_ssr", "width": 640, "height": 360}),
            ("camera-set", "session_camera_set", {"main": {"yaw": 0.0}}),
            ("camera-before", "session_camera_get", {}),
            ("values-before", "session_values_list", {}),
            ("inspect", "inspect", {"package": "godot_ssr", "node": "composite", "resource": "hdr",
                                    "show": "color", "params": {"exposure": 0}}),
            ("dag", "dag", {"package": "godot_ssr", "demo": "room", "nodes": ["composite"]}),
            ("graph_resources", "graph_resources", {"package": "godot_ssr"}),
            ("performance", "performance", {"package": "godot_ssr"}),
            ("camera-after", "session_camera_get", {}),
            ("values-after", "session_values_list", {}),
        ]
        requests = [{"id": key, "method": "tools/call", "params": {"name": name, "arguments": args}}
                    for key, name, args in calls]
        replies = {reply["id"]: reply["result"] for reply in self.exchange(requests, timeout=300)}
        self.assertEqual(replies["camera-before"]["content"][0]["text"],
                         replies["camera-after"]["content"][0]["text"])
        self.assertEqual(replies["values-before"]["content"][0]["text"],
                         replies["values-after"]["content"][0]["text"])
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
                reply = replies[key]
                self.assertFalse(reply["isError"], reply["content"][0])
                metadata_text, image = reply["content"]
                metadata = json.loads(metadata_text["text"])
                for field, value in expected[key].items():
                    self.assertEqual(metadata.get(field), value, f"{key}: metadata `{field}`")
                self.assertEqual(len(metadata["originals"]), 1)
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
        performance = replies["performance"]
        self.assertFalse(performance["isError"], performance["content"][0])
        perf = reply_json(performance)
        self.assertEqual(sorted(perf), ["framesMs", "gpu", "passes", "timestamps", "totalsMs"])
        self.assertIsInstance(perf["passes"], list)
