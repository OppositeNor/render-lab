"""Experiment plan, task-backed run and report MCP tools."""

import base64
import json
import os
from pathlib import Path
import queue
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from typing import TextIO
import unittest
from unittest.mock import patch

from packages.mcp.tools.features import Context, Object, Registry, RpcCall, experiments, utils
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import LAB, lab

try:
    import matplotlib  # noqa: F401
except ImportError:
    matplotlib = None

requires_matplotlib = unittest.skipIf(matplotlib is None, "requires matplotlib")

EXPERIMENT_METHOD = {
    "name": "experiment",
    "available": True,
    "draws": True,
    "description": "Run an experiment",
    "params": utils.parameters([]),
    "needsSession": False,
}
REPORT_SCRIPT = """import json
from pathlib import Path
import sys

directory = Path(sys.argv[1])
assert "--json" in sys.argv, sys.argv
out = Path(sys.argv[sys.argv.index("--out") + 1])
out.mkdir(parents=True, exist_ok=True)
first = out / "sweep.png"
first.write_bytes(b"first")
second = out / "grid.png"
second.write_bytes(b"second")
(out / "report.html").write_text("report", encoding="utf-8")
results = json.loads((directory / "results.json").read_text(encoding="utf-8"))
print(json.dumps({
    "experiment": results["experiment"],
    "runs": [],
    "best": [],
    "report": str(out / "report.html"),
    "images": [str(first), str(second)],
}))
"""


def environment(root: Path) -> dict[str, str]:
    env = dict(os.environ, RENDER_LAB_ROOT=str(root))
    env.pop("RENDER_LAB_BIN", None)
    return env


class ExperimentFeature(unittest.TestCase):
    def test_registration_and_forwarding(self) -> None:
        registry = Registry([EXPERIMENT_METHOD])
        experiments.register(registry)
        self.assertEqual(set(registry.tools), {"experiment_plan", "experiment_run", "experiment_report"})
        self.assertFalse(registry.routes["experiment_plan"].gpu)
        self.assertFalse(registry.routes["experiment_report"].gpu)
        route = registry.routes["experiment_run"]
        self.assertEqual((route.method, route.gpu), ("experiment", True))
        schema = registry.tools["experiment_plan"]["inputSchema"]
        self.assertEqual(schema["required"], ["package", "experiment"])
        self.assertEqual(set(schema["properties"]), {"package", "experiment"})
        self.assertFalse(schema["additionalProperties"])
        self.assertEqual(registry.tools["experiment_report"]["inputSchema"]["required"], ["dir"])

        without = Registry([])
        experiments.register(without)
        self.assertEqual(set(without.tools), {"experiment_plan", "experiment_report"})

    def test_materialize_inputs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ctx = Context(root, environment(root))
            inline = 'name = "inline"\nresolution = [64, 36]\n'
            made = Path(experiments.materialize(ctx, inline))
            self.assertEqual(made.parent.parent, root)
            self.assertEqual(made.read_text(encoding="utf-8"), inline)

            file = root / "local.toml"
            file.write_text(inline, encoding="utf-8")
            self.assertEqual(experiments.materialize(ctx, str(file)), str(file))
            self.assertEqual(experiments.materialize(ctx, "local.toml"), str(file))
            self.assertEqual(experiments.materialize(ctx, "godot_ssr.experiment/x"), "godot_ssr.experiment/x")

            single = experiments.materialize(ctx, 'name = "single"')
            self.assertNotEqual(single, 'name = "single"')
            self.assertEqual(Path(single).read_text(encoding="utf-8"), 'name = "single"')
            with self.assertRaisesRegex(ValueError, "nonblank"):
                experiments.materialize(ctx, "   ")

    def test_plan_command_and_run_preparation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            registry = Registry([EXPERIMENT_METHOD], env={"RENDER_LAB_BIN": "lab"})
            experiments.register(registry)
            inline = 'name = "inline"\n[base.values]\nlevel = 1\n'
            reply = subprocess.CompletedProcess([], 0, b'{"name":"inline","runs":[]}', b"")
            with patch("subprocess.run", return_value=reply) as run:
                result = registry.invoke("experiment_plan", {"package": "example", "experiment": inline}, root)
            self.assertFalse(result["isError"])
            self.assertEqual(result["structuredContent"], {"name": "inline", "runs": []})
            command = run.call_args.args[0]
            self.assertEqual(command[:7], ["lab", "--package", "example", "experiment", "--dry-run", "--json", "--"])
            source = Path(command[7])
            self.assertEqual(source.read_text(encoding="utf-8"), inline)
            self.assertEqual(source.parent.parent, root)

            request = registry.invoke("experiment_run", {"package": "example", "experiment": inline}, root)
            self.assertIsInstance(request, RpcCall)
            self.assertEqual(request.method, "experiment")
            self.assertEqual(request.args["package"], "example")
            self.assertEqual(Path(request.args["file"]).read_text(encoding="utf-8"), inline)
            direct = registry.invoke(
                "experiment_run", {"package": "example", "experiment": "example.experiment/x"}, root
            )
            self.assertEqual(direct, RpcCall("experiment", {"package": "example", "file": "example.experiment/x"}))

            with patch("subprocess.run", return_value=reply) as run:
                registry.invoke("experiment_plan", {"package": "example", "experiment": "local.toml"}, root)
            self.assertEqual(run.call_args.args[0][-1], "local.toml")

    def test_report_handler_invokes_script_and_returns_images(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            script = root / "tools/experiments/report.py"
            script.parent.mkdir(parents=True)
            script.write_text(REPORT_SCRIPT, encoding="utf-8")
            run_dir = root / "run"
            run_dir.mkdir()
            (run_dir / "results.json").write_text('{"experiment":"demo"}', encoding="utf-8")
            ctx = Context(root, environment(root))
            result = experiments.report(ctx, {"dir": str(run_dir)})
            info = json.loads(result["content"][0]["text"])
            report_dir = Path(info["originals"][0]).parent
            self.assertEqual(info["experiment"], "demo")
            self.assertEqual(info["originals"], [str(report_dir / "sweep.png"), str(report_dir / "grid.png")])
            self.assertEqual(result["structuredContent"]["experiment"], "demo")
            self.assertEqual(base64.b64decode(result["content"][1]["data"]), b"first")
            self.assertEqual(base64.b64decode(result["content"][2]["data"]), b"second")
            self.assertTrue((report_dir / "report.html").is_file())

    def test_report_failures(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            run_dir = root / "run"
            run_dir.mkdir()
            ctx = Context(root, environment(root))
            with self.assertRaisesRegex(ValueError, "No experiment output directory"):
                experiments.report(ctx, {"dir": str(root / "missing")})
            with self.assertRaisesRegex(ValueError, "No results.json"):
                experiments.report(ctx, {"dir": str(run_dir)})
            (run_dir / "results.json").write_text('{"experiment":"demo"}', encoding="utf-8")
            with self.assertRaisesRegex(RuntimeError, "report.py was not found"):
                experiments.report(ctx, {"dir": str(run_dir)})

            script = root / "tools/experiments/report.py"
            script.parent.mkdir(parents=True)
            script.write_text("import sys\nprint('bad', file=sys.stderr)\nsys.exit(3)\n", encoding="utf-8")
            with self.assertRaisesRegex(RuntimeError, "exited with 3: bad"):
                experiments.report(ctx, {"dir": str(run_dir)})
            script.write_text("print('not json')\n", encoding="utf-8")
            with self.assertRaisesRegex(RuntimeError, "did not print JSON"):
                experiments.report(ctx, {"dir": str(run_dir)})
            script.write_text('print("{}")\n', encoding="utf-8")
            with self.assertRaisesRegex(RuntimeError, "invalid image paths"):
                experiments.report(ctx, {"dir": str(run_dir)})


class ExperimentTools(McpTestCase):
    def test_catalog_and_plan_match_cli(self) -> None:
        tools = self.tools()
        for name in ("experiment_plan", "experiment_run", "experiment_report"):
            self.assertIn(name, tools)
        self.assertEqual(tools["experiment_run"]["execution"], {"taskSupport": "optional"})
        self.assertEqual(tools["experiment_plan"]["inputSchema"]["required"], ["package", "experiment"])
        self.assertEqual(tools["experiment_report"]["inputSchema"]["required"], ["dir"])

        resource = "godot_ssr.experiment/ssr-quick"
        result = self.tool("experiment_plan", {"package": "godot_ssr", "experiment": resource})
        self.assertFalse(result["isError"], result["content"][0]["text"])
        direct = lab("--package", "godot_ssr", "experiment", resource, "--dry-run", "--json")
        self.assertEqual(direct.returncode, 0, direct.stderr)
        plan = json.loads(result["content"][0]["text"])
        self.assertEqual(plan, json.loads(direct.stdout))
        self.assertEqual(plan["runs"][0]["name"], "base")
        self.assertEqual(plan["reference"]["values"]["ssrEnabled"], 0.0)

    def test_inline_plan_and_failure_recovery(self) -> None:
        inline = "\n".join(
            [
                'name = "inline-plan"',
                'investigation = "godot/ssr"',
                'demo = "room"',
                "resolution = [64, 36]",
                "frames = 1",
                "warmup = 0",
                "repeats = 1",
                'metrics = ["psnr"]',
                "[base.values]",
                "ssrEnabled = 1.0",
                "[reference.values]",
                "ssrEnabled = 0.0",
                "",
            ]
        )
        with tempfile.TemporaryDirectory() as tmp:
            file = Path(tmp) / "inline.toml"
            file.write_text(inline, encoding="utf-8")
            direct = lab("--package", "godot_ssr", "experiment", str(file), "--dry-run", "--json")
            self.assertEqual(direct.returncode, 0, direct.stderr)
        requests = [
            {"id": 1, "method": "tools/call", "params": {
                "name": "experiment_plan", "arguments": {"package": "godot_ssr", "experiment": "not = [valid"}}},
            {"id": 2, "method": "tools/call", "params": {
                "name": "experiment_plan", "arguments": {"package": "godot_ssr", "experiment": inline}}},
        ]
        bad, good = self.exchange(requests)
        self.assertTrue(bad["result"]["isError"])
        self.assertFalse(good["result"]["isError"], good["result"]["content"][0]["text"])
        self.assertEqual(json.loads(good["result"]["content"][0]["text"]), json.loads(direct.stdout))

    def test_invalid_arguments_and_recovery(self) -> None:
        calls = [
            ("experiment_plan", {"package": "godot_ssr"}, "experiment"),
            ("experiment_plan", {"package": "godot_ssr", "experiment": "   "}, "nonblank"),
            ("experiment_plan", {"package": "godot_ssr", "experiment": "x", "extra": 1}, "extra"),
            ("experiment_run", {"package": "no-such-package", "experiment": "x"}, "no-such-package"),
            ("experiment_report", {}, "dir"),
            ("experiment_report", {"dir": "/no/such/report"}, "No experiment output directory"),
        ]
        requests = [
            {"id": i, "method": "tools/call", "params": {"name": name, "arguments": args}}
            for i, (name, args, _) in enumerate(calls, 1)
        ]
        replies = self.exchange(requests)
        for reply, (name, _, expected) in zip(replies, calls):
            with self.subTest(name=name, expected=expected):
                self.assertTrue(reply["result"]["isError"])
                self.assertIn(expected, reply["result"]["content"][0]["text"])

    @requires_matplotlib
    def test_report_tool_with_real_script(self) -> None:
        from PIL import Image

        def stat(mean: float) -> Object:
            return {"mean": mean, "sd": 0.0, "p95": mean}

        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            pictures = directory / "images"
            pictures.mkdir()
            Image.new("RGB", (8, 8), "black").save(pictures / "00-base.png")
            Image.new("RGB", (8, 8), "white").save(pictures / "01-other.png")
            runs = [
                {"name": "base", "image": "images/00-base.png", "flip": None, "varied": {},
                 "summary": {"gpu_ms": stat(2.0), "psnr": stat(20.0)}},
                {"name": "other", "image": "images/01-other.png", "flip": None, "varied": {},
                 "summary": {"gpu_ms": stat(1.0), "psnr": stat(30.0)}},
            ]
            results = {"experiment": "demo", "description": "A report test.", "investigation": "x/y",
                       "reference": None, "varied": [], "metrics": ["gpu_ms", "psnr"], "passes": [], "runs": runs}
            (directory / "results.json").write_text(json.dumps(results), encoding="utf-8")
            manifest = {"describe": "abc", "gpu": {}, "resolution": [8, 8], "frames": 1, "warmup": 0,
                        "repeats": 1, "timestamps": False, "sha256": "00"}
            (directory / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
            result = self.tool("experiment_report", {"dir": str(directory)})
            self.assertFalse(result["isError"], result["content"][0]["text"])
            info = json.loads(result["content"][0]["text"])
            self.assertEqual(info["experiment"], "demo")
            self.assertEqual(len(info["runs"]), 2)
            best = {row["metric"]: row for row in info["best"]}
            self.assertEqual(best["gpu_ms"]["run"], "other")
            self.assertEqual([Path(name).name for name in info["originals"]], ["pareto.png", "grid.png"])
            self.assertEqual(len(result["content"]), 3)
            for block in result["content"][1:]:
                self.assertEqual(block["mimeType"], "image/png")
                self.assertTrue(block["data"].startswith("iVBOR"))

    def test_cooked_report_tool(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "packages").mkdir()
            shutil.copytree(LAB.parents[2] / "packages/mcp", root / "packages/mcp",
                            ignore=shutil.ignore_patterns("__pycache__"))
            built = root / "built"
            env = dict(RENDER_LAB_ROOT=str(root), RENDER_LAB_PACKAGES=str(built), RENDER_LAB_ONLY_PACKAGES="mcp")
            cooked = lab("cook", **env)
            self.assertEqual(cooked.returncode, 0, cooked.stderr)
            script = built / "tools/experiments/report.py"
            script.parent.mkdir(parents=True)
            script.write_text(REPORT_SCRIPT, encoding="utf-8")
            run_dir = root / "run"
            run_dir.mkdir()
            (run_dir / "results.json").write_text('{"experiment":"cooked"}', encoding="utf-8")
            installed = dict(env, RENDER_LAB_ROOT=str(built))
            result = self.tool("experiment_report", {"dir": str(run_dir)}, **installed)
            self.assertFalse(result["isError"], result["content"][0]["text"])
            info = json.loads(result["content"][0]["text"])
            self.assertEqual(info["experiment"], "cooked")
            self.assertEqual(len(info["originals"]), 2)
            self.assertEqual(base64.b64decode(result["content"][1]["data"]), b"first")
            self.assertEqual(base64.b64decode(result["content"][2]["data"]), b"second")


class McpSession:
    """A live MCP stdio session for requests whose results depend on earlier replies."""

    def __init__(self, **env: str) -> None:
        settings = dict(os.environ, RENDER_LAB_PYTHON=sys.executable, RENDER_LAB_ONLY_PACKAGES="render_lab,mcp,godot_ssr")
        settings.update(env)
        self.log = tempfile.TemporaryFile()
        self.process = subprocess.Popen(
            [LAB, "tool", "mcp.mcp"], env=settings, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=self.log, text=True, encoding="utf-8", start_new_session=os.name == "posix",
        )
        self.lines: queue.Queue[Object | None] = queue.Queue()
        self.notifications: list[Object] = []
        self.lock = threading.Lock()
        self.next_id = 0
        assert self.process.stdout
        self.reader = threading.Thread(target=self._read, args=(self.process.stdout,), daemon=True)
        self.reader.start()
        try:
            reply = self.request("initialize", {"protocolVersion": utils.VERSIONS[0]}, timeout=30)
            if "result" not in reply:
                raise RuntimeError(f"initialize failed: {reply}")
            self.send({"method": "notifications/initialized"})
        except BaseException:
            self.close()
            raise

    def _read(self, stream: TextIO) -> None:
        try:
            for line in stream:
                if line.strip():
                    self.lines.put(json.loads(line))
        except (OSError, ValueError):
            pass
        finally:
            self.lines.put(None)

    def send(self, message: Object) -> None:
        assert self.process.stdin
        with self.lock:
            self.process.stdin.write(utils.encode({"jsonrpc": "2.0", **message}) + "\n")
            self.process.stdin.flush()

    def request(self, method: str, params: Object | None = None, *, timeout: float = 90) -> Object:
        self.next_id += 1
        key = self.next_id
        message: Object = {"id": key, "method": method}
        if params is not None:
            message["params"] = params
        self.send(message)
        deadline = time.monotonic() + timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError(f"MCP request {method} timed out after {timeout}s")
            try:
                reply = self.lines.get(timeout=remaining)
            except queue.Empty as exc:
                raise TimeoutError(f"MCP request {method} timed out after {timeout}s") from exc
            if reply is None:
                self.log.seek(0)
                detail = self.log.read().decode("utf-8", "replace")[-4096:]
                raise RuntimeError(f"MCP server stopped: {detail}")
            if "id" not in reply:
                self.notifications.append(reply)
                continue
            if reply["id"] != key:
                raise RuntimeError(f"Unexpected MCP response id {reply['id']}")
            return reply

    def call_tool(self, name: str, args: Object, *, task: bool = False,
                  progress_token: str | None = None, timeout: float = 90) -> Object:
        params: Object = {"name": name, "arguments": args}
        if task:
            params["task"] = {}
        if progress_token is not None:
            params["_meta"] = {"progressToken": progress_token}
        return self.request("tools/call", params, timeout=timeout)

    def close(self) -> None:
        if getattr(self, "process", None):
            if self.process.stdin:
                try:
                    self.process.stdin.close()
                except OSError:
                    pass
            try:
                self.process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                try:
                    if os.name == "posix":
                        os.killpg(self.process.pid, signal.SIGKILL)
                    else:
                        self.process.kill()
                except ProcessLookupError:
                    pass
                self.process.wait(timeout=10)
        if getattr(self, "reader", None):
            self.reader.join(timeout=3)
        if self.process.stdout:
            self.process.stdout.close()
        if getattr(self, "log", None):
            self.log.close()

    def __enter__(self) -> "McpSession":
        return self

    def __exit__(self, *_: object) -> None:
        self.close()


@unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
class ExperimentRunGpu(unittest.TestCase):
    def test_task_progress_matches_cli_and_cancels(self) -> None:
        with McpSession() as session:
            resource = "godot_ssr.experiment/ssr-quick"
            started = session.call_tool(
                "experiment_run", {"package": "godot_ssr", "experiment": resource},
                task=True, progress_token="quick",
            )
            self.assertNotIn("error", started, started)
            task_id = started["result"]["task"]["taskId"]
            finished = session.request("tasks/result", {"taskId": task_id}, timeout=300)
            result = finished["result"]
            self.assertFalse(result["isError"], result["content"][0]["text"])
            status = result["structuredContent"]
            self.assertEqual(status["state"], "passed")
            self.assertTrue(Path(status["out"]).is_dir())
            running = status["result"]
            progress = [
                note["params"] for note in session.notifications
                if note.get("method") == "notifications/progress"
                and note["params"].get("progressToken") == "quick"
            ]
            self.assertTrue(progress)
            self.assertTrue(all(note["_meta"]["io.modelcontextprotocol/related-task"]["taskId"] == task_id for note in progress))
            self.assertTrue(any("[1/1] base" in note["message"] for note in progress), progress)
            with tempfile.TemporaryDirectory() as tmp:
                direct = lab("--package", "godot_ssr", "experiment", resource, "--out", str(Path(tmp) / "cli"))
                self.assertEqual(direct.returncode, 0, direct.stderr)
                cli_manifest = json.loads((Path(tmp) / "cli/manifest.json").read_text(encoding="utf-8"))
                cli_results = json.loads((Path(tmp) / "cli/results.json").read_text(encoding="utf-8"))
            self.assertEqual(running["results"], cli_results)
            volatile = {"command", "started", "finished"}
            self.assertEqual(
                {key: value for key, value in running["manifest"].items() if key not in volatile},
                {key: value for key, value in cli_manifest.items() if key not in volatile},
            )

            long = "\n".join(
                [
                    'name = "long"',
                    'investigation = "godot/ssr"',
                    'demo = "room"',
                    "resolution = [64, 36]",
                    "frames = 1000000",
                    "warmup = 0",
                    "repeats = 1",
                    'metrics = ["cpu_ms"]',
                    "",
                ]
            )
            started = session.call_tool("experiment_run", {"package": "godot_ssr", "experiment": long}, task=True)
            long_id = started["result"]["task"]["taskId"]
            cancelled = session.request("tasks/cancel", {"taskId": long_id}, timeout=60)
            self.assertEqual(cancelled["result"]["status"], "cancelled")
            stopped = session.request("tasks/result", {"taskId": long_id}, timeout=30)
            self.assertTrue(stopped["result"]["isError"])
            self.assertIn("cancelled", stopped["result"]["content"][0]["text"])
            plan = session.call_tool("experiment_plan", {"package": "godot_ssr", "experiment": resource}, timeout=30)
            self.assertFalse(plan["result"]["isError"], plan["result"]["content"][0]["text"])


if __name__ == "__main__":
    unittest.main()
