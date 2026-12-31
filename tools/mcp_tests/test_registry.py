"""Feature discovery, session routing and standalone calls through the shared interface."""

import json
import math
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

from packages.mcp.tools.features import Context, Object, Registry, RpcCall, images, snapshot, utils
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import LAB, lab


class RegistryTests(unittest.TestCase):
    def test_snapshot_keeps_frames_provider_and_original_path(self) -> None:
        registry = Registry([])
        schema = utils.parameters(["page"], page={"type": "string"}, max_side={"type": "integer"})
        with tempfile.TemporaryDirectory() as root:
            png = Path(root) / "frame.png"
            png.write_bytes(b"preview")
            registry.add("snapshot", "Frames", schema, lambda ctx, args: images([png], {}), gpu=True)
            snapshot.register(registry)
            self.assertEqual(list(registry.tools), ["snapshot"])
            result = registry.invoke("snapshot", {"page": "title", "max_side": 256}, Path(root))
            metadata = json.loads(result["content"][0]["text"])
            self.assertEqual(metadata["path"], str(png))
            self.assertEqual(metadata["originals"], [str(png)])

    def test_timeline_snapshot_diagnostics(self) -> None:
        ctx = Context(Path("."), {"RENDER_LAB_BIN": "lab"})
        args = ("render", "--timeline", "test.json", "--snapshot", "0", "--snapshot-dir", "out")
        summary = b"GPU: test device\nrendered 1 frames in 0.1 s (10.0 fps); smallest text 12.0 px\n"
        result = subprocess.CompletedProcess([], 0, b"", summary)
        with patch("subprocess.run", return_value=result):
            self.assertEqual(ctx.cli(*args), "")
            with self.assertRaisesRegex(RuntimeError, "GPU: test device"):
                ctx.cli("values", "--json")
            result.stderr += b"missing asset\n"
            with self.assertRaisesRegex(RuntimeError, "missing asset"):
                ctx.cli(*args)
            result.returncode = 1
            with self.assertRaisesRegex(RuntimeError, "exited with 1"):
                ctx.cli(*args)

    def test_session_availability_and_collisions(self) -> None:
        entry = dict(name="demo.open", available=True, description="Open", params=utils.parameters([]),
                     draws=True, needsSession=False)
        registry = Registry([entry, dict(entry, name="absent", available=False)])
        registry.session("absent")
        registry.session("missing")
        self.assertFalse(registry.tools)
        registry.session("demo.open")
        name = "session_demo_open"
        self.assertEqual(registry.routes[name].method, "demo.open")
        self.assertTrue(registry.routes[name].gpu)
        self.assertEqual(set(registry.tools[name]), {"name", "description", "inputSchema"})
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            registry.add(name, "Collision", utils.parameters([]), Mock(), gpu=False)
        self.assertEqual(registry.routes[name].method, "demo.open")

    def test_custom_rpc_arguments(self) -> None:
        method = dict(name="experiment", available=True, draws=True)
        registry = Registry([method])
        schema = utils.parameters(["experiment"], experiment={"type": "string"})
        prepare = Mock(return_value={"file": "sample"})
        registry.forward("run", "Run", schema, "experiment", prepare)
        registry.forward("live", "Read", schema, "reading.status", prepare)
        self.assertNotIn("live", registry.tools)
        self.assertTrue(registry.routes["run"].gpu)
        with tempfile.TemporaryDirectory() as root:
            self.assertTrue(registry.invoke("run", {}, Path(root))["isError"])
            prepare.assert_not_called()
            request = registry.invoke("run", {"experiment": "sample"}, Path(root))
            self.assertEqual(request, RpcCall("experiment", {"file": "sample"}))

    def test_standalone_schema(self) -> None:
        registry = Registry([])
        handler = Mock(return_value=utils.content("ok"))
        numbers = {"type": "array", "items": {"type": "number"}, "minItems": 1}
        schema = utils.parameters(["node"], node={"type": "string", "minLength": 1},
                                  count={"type": "integer", "minimum": 1, "maximum": 10},
                                  params={"oneOf": [{"type": "string"}, {"type": "object",
                                          "additionalProperties": numbers}]})
        registry.add("inspect", "Inspect", schema, handler, gpu=True)
        with tempfile.TemporaryDirectory() as root:
            for bad in ({}, {"node": ""}, {"node": 1}, {"node": "n", "extra": 1},
                        *({"node": "n", "count": count} for count in (0, 11, True, 3.5)),
                        *({"node": "n", "params": {"x": values}} for values in ([], [False], [math.inf]))):
                with self.subTest(bad=bad):
                    self.assertTrue(registry.invoke("inspect", bad, Path(root))["isError"])
            handler.assert_not_called()
            for params in ("x=2", {"x": [1, 2.5]}):
                result = registry.invoke("inspect", {"node": "n", "params": params}, Path(root))
                self.assertFalse(result["isError"])
            self.assertEqual(handler.call_count, 2)
            self.assertEqual(list(Path(root).iterdir()), [])

    def test_one_of_preserves_sibling_constraints(self) -> None:
        registry = Registry([])
        field = {"type": "string", "oneOf": [{"type": "string"}, {"type": "integer"}]}
        handler = Mock(return_value=utils.content("ok"))
        registry.add("query", "Query", utils.parameters(["key"], key=field), handler, gpu=False)
        with tempfile.TemporaryDirectory() as root:
            self.assertTrue(registry.invoke("query", {"key": 2}, Path(root))["isError"])
            handler.assert_not_called()
            self.assertFalse(registry.invoke("query", {"key": "x"}, Path(root))["isError"])

    def test_outputs_and_failures(self) -> None:
        def write(ctx: Context, args: Object) -> Object:
            path = ctx.directory / "report"
            path.write_bytes(b"test")
            if args["fail"]:
                raise RuntimeError("report failed")
            return utils.content(str(path))

        registry = Registry([])
        registry.add("report", "Write", utils.parameters(["fail"], fail={"type": "boolean"}), write, gpu=False)
        with tempfile.TemporaryDirectory() as root:
            paths = []
            for _ in range(2):
                answer = registry.invoke("report", {"fail": False}, Path(root))
                paths.append(Path(json.loads(answer["content"][0]["text"])))
            self.assertNotEqual(*paths)
            failed = registry.invoke("report", {"fail": True}, Path(root))
            self.assertTrue(failed["isError"])
            self.assertEqual(set(Path(root).iterdir()), {p.parent for p in paths})
            self.assertTrue(all(p.is_file() for p in paths))

    def test_cli_uses_host_environment_and_private_input(self) -> None:
        env = {"RENDER_LAB_BIN": "some lab"}
        ctx = Context(Path("."), env)
        with patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, b"ok", b"")) as run:
            self.assertEqual(ctx.cli("story", "check", package="test", stdin=b"document"), "ok")
        self.assertEqual(run.call_args.args[0], ["some lab", "--package", "test", "story", "check"])
        self.assertEqual(run.call_args.kwargs["env"], env)
        self.assertEqual(run.call_args.kwargs["input"], b"document")


class CookedFeatures(McpTestCase):
    def test_drop_in_feature(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            source = Path(root) / "packages/mcp"
            shutil.copytree(LAB.parents[2] / "packages/mcp", source, ignore=shutil.ignore_patterns("__pycache__"))
            feature = source / "tools/features/example.py"
            feature.write_text("""
from . import Context, Object, Registry, utils

def echo(ctx: Context, args: Object) -> Object:
    return utils.content(args["value"])

def register(registry: Registry) -> None:
    registry.add("example_echo", "Echo", utils.parameters(["value"], value={"type": "string"}), echo, gpu=False)
""", encoding="utf-8")
            (feature.parent / "_private.py").write_text("raise AssertionError()", encoding="utf-8")
            built = Path(root) / "built"
            env = dict(RENDER_LAB_ROOT=root, RENDER_LAB_PACKAGES=str(built), RENDER_LAB_ONLY_PACKAGES="mcp")
            cook = lab("cook", **env)
            self.assertEqual(cook.returncode, 0, cook.stderr)
            # Use only the cooked package, as on an installed release.
            installed = dict(env, RENDER_LAB_ROOT=str(built))
            tools = self.tools(**installed)
            self.assertIn("session_open", tools)
            self.assertEqual(tools["example_echo"]["inputSchema"]["required"], ["value"])
            self.assertTrue(self.tool("example_echo", {}, **installed)["isError"])
            answer = self.tool("example_echo", {"value": "你好"}, **installed)
            self.assertEqual(json.loads(answer["content"][0]["text"]), "你好")
            feature.unlink()
            self.assertNotIn("example_echo", self.tools(**env))
