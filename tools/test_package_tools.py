"""End-to-end tests against the release binary. No GPU or Python dependencies needed."""

import base64
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

from packages.mcp.tools import mcp_utils as utils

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


def mcp_session(lines: str, count: int, tool: str = "mcp", *, timeout: float = 90,
                **overrides: str) -> subprocess.CompletedProcess[str]:
    """Keep stdin open until the replies arrive. Closing it abandons queued work."""
    env = dict(os.environ, RENDER_LAB_PYTHON=sys.executable, RENDER_LAB_ONLY_PACKAGES="render_lab,mcp,godot_ssr")
    env.update(overrides)
    with tempfile.TemporaryFile() as log, subprocess.Popen(
        [LAB, "tool", tool], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        stderr=log, text=True, encoding="utf-8", start_new_session=os.name == "posix",
    ) as child:
        assert child.stdin and child.stdout
        expired = threading.Event()

        def stop() -> None:
            if os.name == "posix":
                # The Python adapter inherits the launcher's group and holds the reply pipe open.
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            else:
                # The Windows launcher owns a kill-on-close job.
                child.kill()

        def expire() -> None:
            expired.set()
            stop()

        timer = threading.Timer(timeout, expire)
        timer.start()
        try:
            child.stdin.write(lines)
            child.stdin.flush()
            replies = []
            while count and (line := child.stdout.readline()):
                replies.append(line)
                if "id" in json.loads(line):
                    count -= 1
            output = "".join(replies)
            child.stdin.close()
            child.wait()
        except BaseException:
            # A broken input pipe can leave the launcher alive and its context manager waiting.
            stop()
            child.wait()
            raise
        finally:
            timer.cancel()
            timer.join()
        if expired.is_set():
            raise subprocess.TimeoutExpired(child.args, timeout)
        log.seek(0)
        return subprocess.CompletedProcess(child.args, child.returncode, output, log.read().decode("utf-8"))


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

    def test_local_pages(self) -> None:
        def render(*args: str, **kwargs: object) -> str:
            Path(args[2]).touch()
            return ""

        with tempfile.TemporaryDirectory() as root, patch.object(utils, "cli", side_effect=render) as cli:
            for page in ("config", "title-card", "trial", "select-download"):
                utils.snapshot(Path(root), page)
                self.assertEqual(cli.call_args.args[3:], ("--page", page))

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
        def partial(*args: str, **kwargs: object) -> str:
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
    @unittest.skipUnless(os.name == "posix", "Unix launcher process group")
    def test_broken_input_stops_launcher_before_context_exit(self) -> None:
        spawn = subprocess.Popen
        children = []

        def launch(command: list[str], **kwargs: object) -> subprocess.Popen[str]:
            script = "import os, time; os.close(0); time.sleep(5)"
            child = spawn([sys.executable, "-c", script], **kwargs)
            children.append(child)
            return child

        started = time.monotonic()
        with patch.object(subprocess, "Popen", launch), self.assertRaises(BrokenPipeError):
            mcp_session("x" * 2_000_000, 1, timeout=1)
        self.assertLess(time.monotonic() - started, 3)
        self.assertEqual(children[0].returncode, -signal.SIGKILL)

    @unittest.skipUnless(os.name == "posix", "Unix launcher process group")
    def test_timeout_stops_adapter_holding_reply_pipe(self) -> None:
        spawn = subprocess.Popen
        launcher = ("import subprocess, sys; "
                    "subprocess.run([sys.executable, '-c', 'import time; time.sleep(5)'])")
        children = []

        def launch(command: list[str], **kwargs: object) -> subprocess.Popen[str]:
            child = spawn([sys.executable, "-c", launcher], **kwargs)
            children.append(child)
            return child

        started = time.monotonic()
        with patch.object(subprocess, "Popen", launch), self.assertRaises(subprocess.TimeoutExpired):
            mcp_session("", 1, timeout=0.5)
        self.assertLess(time.monotonic() - started, 3)
        self.assertEqual(children[0].returncode, -signal.SIGKILL)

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
            {"id": 5, "method": "tools/call", "params": {"name": "session_missing"}},
            {"id": 6, "method": "ping"},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = mcp_session(lines, 6)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        order = [1, "list", 3, 4, 5, 6]
        self.assertCountEqual([r["id"] for r in replies], order)
        replies.sort(key=lambda reply: order.index(reply["id"]))
        self.assertIn("cancel", replies[0]["result"]["capabilities"]["tasks"])
        tools = {t["name"]: t for t in replies[1]["result"]["tools"]}
        self.assertEqual(tools["snapshot"]["inputSchema"]["required"], ["page"])
        self.assertIn("session_reload", tools)
        self.assertEqual(tools["session_experiment"]["execution"]["taskSupport"], "optional")
        self.assertNotIn("ffmpeg", tools["session_selftest"]["inputSchema"]["properties"])
        self.assertEqual(tools["query_layout"]["inputSchema"]["properties"], {"package": {"type": "string"}})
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
        result = mcp_session(lines, 6)
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual(replies[0]["error"]["code"], -32700)
        self.assertEqual(replies[1]["error"]["code"], -32600)
        self.assertEqual(replies[2]["result"]["protocolVersion"], "2025-11-25")
        by_id = {r["id"]: r for r in replies}
        self.assertTrue(by_id[3]["result"]["isError"])
        self.assertIn("missing-parameter", by_id[3]["result"]["content"][0]["text"])
        self.assertEqual(sum(r.get("error", {}).get("code") == -32700 for r in replies), 2)
        self.assertTrue(by_id[4]["result"]["tools"])

    def test_mcp_does_not_negotiate_a_batch_only_version(self) -> None:
        lines = (
            '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}\n'
            '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
            '{"jsonrpc":"2.0","id":2,"method":"ping"}\n'
        )
        result = mcp_session(lines, 2)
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
            ("list_investigations", {}), ("packages", {}),
            ("session_open", {"package": "godot_ssr", "demo": "room", "width": 640, "height": 360}),
            ("session_values_set", {"values": {"floorRoughness": 0.3}}),
            ("query_layout", {"package": "godot_ssr"}),
            ("snapshot", {"page": "loading", "width": 320, "height": 180}),
            ("session_camera_get", {}), ("session_step", {"frames": 1}), ("session_read", {"maxSide": 256}),
        ]:
            requests.append({"id": key, "method": "tools/call",
                             "params": {"name": key, "arguments": args}})
        lines = "".join(json.dumps({"jsonrpc": "2.0", **r}) + "\n" for r in requests)
        result = mcp_session(lines, len(requests) - 1, "mcp.mcp")
        self.assertEqual(result.returncode, 0, result.stderr)
        replies = [json.loads(line) for line in result.stdout.splitlines()]
        self.assertEqual([r["id"] for r in replies], [r["id"] for r in requests if "id" in r])
        self.assertIn("godot_ssr", replies[1]["result"]["content"][0]["text"])
        self.assertIn("floorRoughness", replies[4]["result"]["content"][0]["text"])
        layout = json.loads(lab("--package", "godot_ssr", "layout", "--json").stdout)
        self.assertEqual(json.loads(replies[5]["result"]["content"][0]["text"]), layout)
        for reply in replies[1:]:
            self.assertFalse(reply["result"]["isError"], reply["result"]["content"][0])
        snapshot = base64.b64decode(replies[6]["result"]["content"][1]["data"], validate=True)
        self.assertEqual(int.from_bytes(snapshot[16:20], "big"), 320)
        self.assertEqual(int.from_bytes(snapshot[20:24], "big"), 180)
        metadata, image = replies[-1]["result"]["content"]
        self.assertEqual(image["mimeType"], "image/png")
        png = base64.b64decode(image["data"], validate=True)
        self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
        self.assertEqual(int.from_bytes(png[16:20], "big"), 256)
        self.assertEqual(json.loads(metadata["text"])["width"], 256)
