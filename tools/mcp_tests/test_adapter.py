"""Exercise the adapter without installing packages or drawing frames."""

import asyncio
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import AsyncMock, Mock, patch

from packages.mcp.tools import mcp


class Adapter(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "Cargo.toml").touch()
        self.binary = self.root / "lab"
        self.binary.touch()
        self.lab = mcp.Lab(self.root, self.binary, self.root)
        self.server = mcp.Server(self.lab)
        self.server.version = mcp.utils.VERSIONS[0]
        self.server.ready = True
        self.addAsyncCleanup(self.server.rpc.close)
        cli = mcp.utils.cli

        def fixture_cli(*args: str, **kwargs: object) -> str:
            if args == ("home", "--help"):
                # The frames module builds its page description from the selected binary.
                return "--page <PAGE>\n  title, loading, viewer:<demo>\n"
            return cli(*args, **kwargs)

        help_text = patch.object(mcp.utils, "cli", fixture_cli)
        help_text.start()
        self.addCleanup(help_text.stop)

    def test_cli(self) -> None:
        self.lab = mcp.Lab(self.root, Path(sys.executable), self.root)
        self.assertEqual(json.loads(self.lab.context.cli("-c", "print('[1]')")), [1])
        with self.assertRaises(json.JSONDecodeError):
            json.loads(self.lab.context.cli("-c", "print('bad')"))
        with self.assertRaisesRegex(RuntimeError, "exited with 3: detail"):
            self.lab.context.cli("-c", "import sys; print('detail', file=sys.stderr); sys.exit(3)")
        with self.assertRaisesRegex(RuntimeError, "diagnostic: incomplete"):
            self.lab.context.cli("-c", "import sys; print('{}'); print('incomplete', file=sys.stderr)")
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            self.lab.context.cli("-c", "import time; time.sleep(20)", timeout=0.1)

    async def test_rpc_restart_and_notifications(self) -> None:
        script = """
import json, os, sys
for line in sys.stdin:
    request = json.loads(line)
    print(json.dumps({"method": "note"}))
    print(json.dumps({"id": request["id"], "result": {"methods": [], "pid": os.getpid()}}), flush=True)
"""
        spawn = subprocess.Popen
        notes: list[mcp.Object] = []
        rpc = self.server.rpc
        rpc.notify = notes.append

        def fake(command: list[str], **kwargs: object) -> subprocess.Popen[str]:
            return spawn([sys.executable, "-c", script], **kwargs)

        with patch.object(subprocess, "Popen", fake):
            await self.server.refresh()
            first = (await rpc.request("get", {}))["result"]["pid"]
            await self.server.refresh()
            self.assertEqual((await rpc.request("get", {}))["result"]["pid"], first)
            os.utime(self.binary, (10, 10))
            await self.server.refresh()
            self.assertNotEqual((await rpc.request("get", {}))["result"]["pid"], first)
            self.assertEqual(notes, [{"method": "note"}] * 5)
            await rpc.close()
            status = await self.server.handle("tools/call", {"name": "status"})
            self.assertFalse(status["result"]["structuredContent"]["rpcAlive"])

    async def test_installed_binary_lock(self) -> None:
        missing = self.root / "absent-checkout"
        with patch.object(Path, "home", return_value=self.root):
            lock = mcp.Gpu(missing)
            await lock.acquire()
            lock.release()
            self.assertFalse(missing.exists())
            self.assertEqual(lock.path, mcp.Gpu(self.root / "another-install").path)

    async def test_cancel_after_child_exit(self) -> None:
        job = mcp.Job(5, None, task_id="id")
        self.server.tasks["id"] = job

        async def finished(method: str, args: mcp.Object) -> mcp.Object:
            job.status = "completed"
            job.done.set()
            return {"result": {"cancelled": False, "state": "passed"}}

        self.server.rpc.request = finished
        reply = await self.server.handle("tasks/cancel", {"taskId": "id"})
        self.assertEqual(reply["error"]["code"], -32602)
        self.assertEqual(job.status, "completed")

    async def test_package_and_output_arguments(self) -> None:
        self.server.register([])
        self.server.refresh = AsyncMock()
        mock = patch.object(mcp.features.Context, "cli", return_value="a  eng/path  Some title\n")
        cli = mock.start()
        self.addCleanup(mock.stop)
        for args in ({}, {"package": "-x"}, {"package": "other"}, {"package": "a", "out": "/tmp"}):
            reply = await self.server.handle("tools/call", {"name": "query_layout", "arguments": args})
            self.assertTrue(reply["result"]["isError"])
        cli.assert_called_once_with("--list")
        report = {"checks": [{"matches": False}]}
        cli.side_effect = ["a  eng/path  Some title\n", json.dumps(report)]
        reply = await self.server.handle("tools/call", {"name": "query_layout", "arguments": {"package": "a:eng/path"}})
        cli.assert_called_with("layout", "--json", package="a:eng/path")
        self.assertEqual(json.loads(reply["result"]["content"][0]["text"]), report)
        self.assertFalse(self.server.gpu.path.exists())

    async def test_lock_contention(self) -> None:
        other = mcp.Gpu(self.root)
        await other.acquire()
        try:
            with self.assertRaises(asyncio.TimeoutError):
                await asyncio.wait_for(self.server.gpu.acquire(), 0.2)
        finally:
            other.release()
        await asyncio.wait_for(self.server.gpu.acquire(), 1)
        self.server.gpu.release()

    async def test_build_lock_refuses_preview(self) -> None:
        server = self.server
        server.register([])
        server.refresh = AsyncMock()
        server.run_feature = AsyncMock()
        other = mcp.Gpu(self.root)
        await other.acquire()
        self.addCleanup(other.release)
        call = server.handle("tools/call", {"name": "beat_preview", "arguments": {"package": "pkg", "beat": "b"}})
        reply = await asyncio.wait_for(call, 3)
        self.assertTrue(reply["result"]["isError"])
        self.assertIn("GPU busy", reply["result"]["content"][0]["text"])
        server.run_feature.assert_not_awaited()

    async def test_job_ids_do_not_cross_rpc_restarts(self) -> None:
        server = self.server
        methods = [{"name": key, "params": {"properties": {"id": {}}}, "description": key,
                    "available": True, "needsSession": False, "draws": key == "selftest"}
                   for key in ("selftest", "job.status", "job.cancel")]
        controls: list[tuple[str, int]] = []
        server.rpc.alive = lambda: server.rpc.stamp is not None

        async def start(stamp: int) -> None:
            server.rpc.stamp = stamp

        async def request(method: str, args: mcp.Object) -> mcp.Object:
            if method == "describe":
                return {"result": {"methods": methods}}
            if method == "selftest":
                return {"result": {"job": 1}}
            if asyncio.current_task() is not server.monitor:
                controls.append((method, args["id"]))
            return {"result": {"id": args["id"], "state": "passed"}}

        server.rpc.start = start
        server.rpc.request = request

        async def launch() -> int:
            reply = await server.handle("tools/call", {"name": "session_selftest"})
            return reply["result"]["structuredContent"]["job"]

        old = await launch()
        await server.monitor
        os.utime(self.binary, (10, 10))
        new = await launch()
        self.assertNotEqual(old, new)
        self.assertFalse(server.monitor.done())
        for method in ("session_job_status", "session_job_cancel"):
            reply = await server.handle("tools/call", {"name": method, "arguments": {"id": old}})
            self.assertTrue(reply["result"]["isError"])
            self.assertIn("unknown-job", reply["result"]["content"][0]["text"])
        self.assertEqual(controls, [])
        for method in ("session_job_status", "session_job_cancel"):
            reply = await server.handle("tools/call", {"name": method, "arguments": {"id": new}})
            self.assertEqual(reply["result"]["structuredContent"]["id"], new)
        self.assertEqual(controls, [("job.status", 1), ("job.cancel", 1)])
        await server.monitor

    def step_catalog(self) -> None:
        methods = [{"name": "step", "params": {"properties": {}}, "description": "step",
                    "available": True, "needsSession": True, "draws": True}]
        self.server.register(methods)

    async def test_shutdown_with_input_still_open(self) -> None:
        read, write = os.pipe()
        with os.fdopen(read, "rb") as stream, os.fdopen(write, "wb") as client, patch.object(sys, "stdin", stream):
            run = asyncio.create_task(self.server.run())
            await asyncio.sleep(0)
            run.cancel()
            with self.assertRaises(asyncio.CancelledError):
                await asyncio.wait_for(run, 1)
            self.assertFalse(client.closed)

    async def test_legacy_status_shortcuts(self) -> None:
        server = self.server
        server.version = "2024-11-05"
        async with server.queue:
            busy = await asyncio.wait_for(server.handle("tools/call", {"name": "status"}), 1)
        server.rpc.stamp = 123
        stopped = await server.handle("tools/call", {"name": "status"})
        for reply in (busy, stopped):
            self.assertNotIn("structuredContent", reply["result"])
            self.assertIn("rpcAlive", reply["result"]["content"][0]["text"])

    async def test_cancelled_snapshot_keeps_lock_until_worker_exits(self) -> None:
        server = self.server
        server.register([])
        server.refresh = AsyncMock()
        started = asyncio.Event()
        finish = threading.Event()
        loop = asyncio.get_running_loop()

        def render(*args: object, **kwargs: object) -> Path:
            loop.call_soon_threadsafe(started.set)
            finish.wait(3)
            return self.binary

        with patch.object(mcp.utils, "snapshot", render):
            call = asyncio.create_task(server.handle("tools/call", {"name": "snapshot", "arguments": {"page": "trial"}}))
            await asyncio.wait_for(started.wait(), 1)
            call.cancel()
            try:
                await asyncio.sleep(0)
                self.assertFalse(call.done())
                self.assertIsNotNone(server.gpu.file)
            finally:
                finish.set()
            with self.assertRaises(asyncio.CancelledError):
                await call
            self.assertIsNone(server.gpu.file)

    async def test_cancel_queued_requests_by_id(self) -> None:
        server = self.server
        server.refresh = AsyncMock()
        server.rpc.request = AsyncMock(return_value={"result": {}})
        methods = [{"name": key, "params": {"properties": {"values": {}}}, "description": key,
                    "available": True, "needsSession": False, "draws": key == "selftest"} for key in ("values.set", "selftest")]
        server.register(methods)

        def request(key: int | str, name: str) -> bytes:
            args = {"values": {"scale": 1}} if name == "values_set" else {}
            return json.dumps({"jsonrpc": "2.0", "id": key, "method": "tools/call",
                               "params": {"name": "session_" + name, "arguments": args}}).encode()

        async with server.queue:
            calls = [asyncio.create_task(server.respond(request(key, name))) for key, name in
                     [(7, "values_set"), ("job", "selftest"), ("7", "values_set")]]
            await asyncio.sleep(0)
            self.assertEqual(len(server.waiters), 3)
            for key in (7, "job"):
                cancel = {"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": key}}
                self.assertIsNone(await server.respond(json.dumps(cancel).encode()))
        first, second, kept = await asyncio.gather(*calls)
        self.assertIsNone(first)
        self.assertIsNone(second)
        self.assertEqual(kept["id"], "7")
        server.rpc.request.assert_awaited_once_with("values.set", {"values": {"scale": 1}})
        self.assertFalse(server.requests)
        self.assertFalse(server.cancelled)

    async def test_cpu_checks_run_while_render_owns_queue(self) -> None:
        self.server.register([])
        routes = self.server.registry.routes
        for name in ("script_check", "math_check", "formulas", "i18n_check", "story_check", "lamlet"):
            self.assertTrue(routes[name].concurrent)
            self.assertFalse(routes[name].gpu)
        self.assertTrue(routes["selftest"].gpu)
        self.assertFalse(routes["selftest"].concurrent)
        params = {"name": "formulas", "arguments": {"files": ["math.ftl"]}}
        child = subprocess.CompletedProcess([], 0, b"[]", b"")
        async with self.server.queue:
            with patch.object(mcp.utils, "run_cli", return_value=child):
                reply = await asyncio.wait_for(self.server.handle("tools/call", params), 2)
        self.assertTrue(reply["result"]["structuredContent"]["passed"])

    async def test_invalid_snapshot_does_not_wait_for_gpu_or_package(self) -> None:
        server = self.server
        server.register([])
        server.refresh = AsyncMock()
        server.lab.validate = AsyncMock()
        other = mcp.Gpu(self.root)
        await other.acquire()
        try:
            for args in ({}, {"page": "loading", "package": "pkg", "width": False}):
                invalid = server.handle("tools/call", {"name": "snapshot", "arguments": args})
                replies = asyncio.gather(invalid, server.handle("tools/list", {}))
                reply, listing = await asyncio.wait_for(replies, 1)
                self.assertTrue(reply["result"]["isError"])
                self.assertIn("snapshot.", reply["result"]["content"][0]["text"])
                self.assertTrue(listing["result"]["tools"])
            server.lab.validate.assert_not_awaited()
        finally:
            other.release()

    async def test_withdraw_control_waiting_for_status_poll(self) -> None:
        server = self.server
        server.register([dict(name="job.cancel", description="Cancel", available=True, needsSession=False,
                              params=mcp.utils.parameters(["id"], id={"type": "integer"}), draws=False)])
        server.job_numbers[1] = 42
        finished = asyncio.Event()
        server.monitor = asyncio.create_task(finished.wait())
        request = {"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                   "params": {"name": "session_job_cancel", "arguments": {"id": 1}}}
        with patch.object(mcp.utils, "Rpc") as client:
            await server.rpc.start(1)
            async with server.rpc.lock:
                control = asyncio.create_task(server.respond(json.dumps(request).encode()))
                await asyncio.sleep(0)
                self.assertIs(server.requests[7], control)
                await server.respond(b'{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":7}}')
            self.assertIsNone(await control)
            client.return_value.request.assert_not_called()
        finished.set()
        await server.monitor

    async def test_cancel_during_package_validation(self) -> None:
        server = self.server
        server.refresh = AsyncMock()
        server.register([])
        server.registry.invoke = Mock()
        validating = asyncio.Event()
        resume = asyncio.Event()

        async def validate(package: str) -> None:
            validating.set()
            await resume.wait()

        server.lab.validate = validate
        request = {"jsonrpc": "2.0", "method": "tools/call", "id": 0, "params": {
            "name": "snapshot", "arguments": {"package": "pkg", "page": "loading"}}}
        call = asyncio.create_task(server.respond(json.dumps(request).encode()))
        await asyncio.wait_for(validating.wait(), 1)
        await server.respond(b'{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":0}}')
        resume.set()
        self.assertIsNone(await call)
        server.registry.invoke.assert_not_called()
        self.assertIsNone(server.gpu.file)

    async def test_disconnect_drops_wait_queued_on_rpc_lock(self) -> None:
        rpc = self.server.rpc
        with patch.object(mcp.utils, "Rpc") as client:
            await rpc.start(1)
            async with rpc.lock:
                waiting = asyncio.create_task(rpc.request("wait", {"seconds": 600}))
                await asyncio.sleep(0)
                rpc.begin_shutdown()
            with self.assertRaisesRegex(RuntimeError, "input closed"):
                await waiting
            client.return_value.request.assert_not_called()

    async def test_disconnect_allows_cooperative_job_cancellation(self) -> None:
        server = self.server
        job = mcp.Job(1, None)
        await server.gpu.acquire()
        calls = []

        async def request(method: str, args: mcp.Object) -> mcp.Object:
            calls.append(method)
            return {"result": {"state": "cancelled" if "job.cancel" in calls else "running"}}

        server.rpc.request = request
        server.monitor = asyncio.create_task(server.watch(job))
        with tempfile.TemporaryFile() as stream, patch.object(sys, "stdin", stream):
            await asyncio.wait_for(server.run(), 2)
        self.assertEqual(calls[-2:], ["job.cancel", "job.status"])
        self.assertEqual(job.status, "cancelled")
        self.assertIsNone(server.gpu.file)

    async def test_disconnect_interrupts_active_wait(self) -> None:
        await self.disconnect_during("wait")

    async def test_disconnect_reaps_stalled_draw_before_gpu_release(self) -> None:
        with patch.object(mcp, "SHUTDOWN_GRACE", 0.1):
            await self.disconnect_during("read")

    @unittest.skipUnless(os.name == "posix", "Unix RPC job process groups")
    async def test_disconnect_stops_separate_job_group_before_gpu_release(self) -> None:
        await self.check_group_cleanup(crash=False)

    @unittest.skipUnless(os.name == "posix", "Unix RPC job process groups")
    async def test_rpc_crash_stops_separate_job_group_before_gpu_release(self) -> None:
        await self.check_group_cleanup(crash=True)

    async def check_group_cleanup(self, crash: bool) -> None:
        server = self.server
        spawn = subprocess.Popen
        script = """
import os, subprocess, sys, time
sys.stdin.readline()
job = 'import os, time; os.setpgrp(); print("ready", flush=True); time.sleep(8)'
subprocess.Popen([sys.executable, "-c", job], stdout=int(sys.argv[1]))
if sys.argv[2] == "crash":
    sys.stdin.readline()
    sys.exit(2)
time.sleep(8)
"""
        read, write = os.pipe()

        def launcher(command: list[str], **kwargs: object) -> subprocess.Popen[str]:
            return spawn([sys.executable, "-c", script, str(write), "crash" if crash else "stall"],
                         pass_fds=(write,), **kwargs)

        with os.fdopen(write, "wb"), patch.object(subprocess, "Popen", launcher):
            await server.rpc.start(1)
        child = server.rpc.client.process
        job = mcp.Job(1, None)
        await server.gpu.acquire()
        server.monitor = asyncio.create_task(server.watch(job))
        release = server.gpu.release
        stopped = []

        def record_release() -> None:
            # Only EOF proves both the stalled RPC and the job closed their copies of the pipe.
            stopped.append(pipe.read(1) == b"")
            release()

        with os.fdopen(read, "rb", buffering=0) as pipe, tempfile.TemporaryFile() as stream:
            self.assertEqual(await asyncio.to_thread(pipe.readline), b"ready\n")
            os.set_blocking(read, False)
            server.gpu.release = record_release
            if crash:
                # Exit only after the job leads a separate process group.
                child.stdin.write("exit\n")
                child.stdin.flush()
                await asyncio.wait_for(server.monitor, 3)
                self.assertEqual(child.returncode, 2)
            else:
                with patch.object(sys, "stdin", stream), patch.object(mcp, "SHUTDOWN_GRACE", 0.1):
                    await asyncio.wait_for(server.run(), 3)
        self.assertEqual(stopped, [True])
        self.assertIsNotNone(child.returncode)
        self.assertEqual(job.status, "failed")

    async def disconnect_during(self, method: str) -> None:
        server = self.server
        server.refresh = AsyncMock()
        methods = [{"name": method, "params": {"properties": {}}, "description": method,
                    "available": True, "needsSession": False, "draws": method == "read"}]
        server.register(methods)
        spawn = subprocess.Popen

        def sleeper(command: list[str], **kwargs: object) -> subprocess.Popen[str]:
            return spawn([sys.executable, "-c", "import sys,time; sys.stdin.readline(); time.sleep(5)"], **kwargs)

        with patch.object(subprocess, "Popen", sleeper):
            await server.rpc.start(1)
        child = server.rpc.client.process
        releases = []
        release = server.gpu.release

        def record_release() -> None:
            releases.append(child.returncode)
            release()

        server.gpu.release = record_release
        read, write = os.pipe()
        with os.fdopen(read, "rb") as stream, os.fdopen(write, "wb") as client, patch.object(sys, "stdin", stream):
            message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "session_" + method}}
            client.write(json.dumps(message).encode() + b"\n")
            client.flush()
            run = asyncio.create_task(server.run())
            for _ in range(100):
                if server.rpc.lock.locked():
                    break
                await asyncio.sleep(0.01)
            self.assertTrue(server.rpc.lock.locked())
            self.assertEqual(server.rpc.waiting, method == "wait")
            client.close()
            await asyncio.wait_for(run, 2)
        self.assertIsNotNone(child.poll())
        self.assertIsNone(server.rpc.client)

        if method == "read":
            self.assertEqual(releases, [child.returncode])

    async def test_disconnect_abandons_gpu_and_queue_waiters(self) -> None:
        server = self.server
        self.step_catalog()
        server.refresh = AsyncMock()
        server.rpc.request = AsyncMock()
        other = mcp.Gpu(self.root)
        await other.acquire()
        self.addCleanup(other.release)
        line = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                           "params": {"name": "session_step"}}).encode()
        read, write = os.pipe()
        with os.fdopen(read, "rb") as stream, os.fdopen(write, "wb") as client, patch.object(sys, "stdin", stream):
            client.write(line + b"\n" + line.replace(b'"id": 1', b'"id": 2') + b"\n")
            client.flush()
            run = asyncio.create_task(server.run())
            for _ in range(100):
                if len(server.waiters) == 2:
                    break
                await asyncio.sleep(0.01)
            self.assertEqual(len(server.waiters), 2)
            client.close()
            await asyncio.wait_for(run, 1)
        self.assertFalse(server.queue.locked())
        self.assertFalse(server.waiters)
        server.rpc.request.assert_not_awaited()

    async def test_tool_removed_or_changed_while_waiting_for_gpu(self) -> None:
        server = self.server
        server.rpc.request = AsyncMock()
        line = json.dumps({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                           "params": {"name": "session_step"}}).encode()

        async def refresh() -> None:
            if not server.gpu.file:
                return
            if removed:
                server.register([])
            else:
                server.registry.tools["session_step"]["inputSchema"] = {"properties": {}, "required": ["frames"]}

        server.refresh = refresh
        for removed in (True, False):
            self.step_catalog()
            reply = await server.respond(line)
            self.assertEqual(reply["id"], 3)
            self.assertTrue(reply["result"]["isError"])
            self.assertIn("tools/list", reply["result"]["content"][0]["text"])
            self.assertIsNone(server.gpu.file)
            self.assertEqual(await server.handle("ping", {}), {"result": {}})
        server.rpc.request.assert_not_awaited()

    async def test_forwarded_job_uses_host_session_and_gpu(self) -> None:
        server = self.server
        server.refresh = AsyncMock()
        methods = [{"name": "experiment", "description": "Run", "available": True,
                    "params": mcp.utils.parameters([]), "draws": True, "needsSession": False}]
        registry = mcp.features.catalog(methods, env=self.lab.env)
        prepared = []

        def prepare(ctx: mcp.features.Context, args: mcp.Object) -> mcp.Object:
            prepared.append((server.gpu.file is not None, ctx.env, ctx.directory))
            return {"file": args["document"]}

        schema = mcp.utils.parameters(["document"], document={"type": "string"})
        registry.forward("run_document", "Run a document", schema, "experiment", prepare)
        with patch.object(mcp.features, "catalog", return_value=registry):
            server.register(methods)
        self.assertEqual(registry.tools["run_document"]["execution"], {"taskSupport": "optional"})
        server.rpc.request = AsyncMock(side_effect=[{"result": {"job": 42}}, {"result": {"state": "passed"}}])
        params = {"name": "run_document", "arguments": {"document": "sample"}, "task": {}}
        reply = await server.handle("tools/call", params)
        await server.monitor
        self.assertTrue(prepared[0][0])
        self.assertEqual(prepared[0][1], self.lab.env)
        self.assertEqual(prepared[0][2].parent, self.root)
        method, args = server.rpc.request.await_args_list[0].args
        self.assertEqual((method, args["file"]), ("experiment", "sample"))
        self.assertEqual(Path(args["out"]).parent, self.root)
        server.rpc.request.assert_awaited_with("job.status", {"id": 42})
        self.assertEqual(server.tasks[reply["result"]["task"]["taskId"]].status, "completed")
        self.assertIsNone(server.gpu.file)

    async def test_job_holds_gpu_until_reaped(self) -> None:
        server = self.server
        server.refresh = AsyncMock()
        methods = [{"name": key, "params": {"properties": {}}, "description": key,
                    "available": True, "needsSession": False, "draws": True} for key in ("selftest", "step")]
        server.register(methods)
        cancelling = asyncio.Event()
        reaped = asyncio.Event()

        async def request(method: str, args: mcp.Object) -> mcp.Object:
            if method == "selftest":
                return {"result": {"job": 4}}
            if method == "job.cancel":
                cancelling.set()
                return {"result": {"cancelling": True}}
            if method == "job.status":
                server.rpc.notify({"method": "job.progress", "params": {"job": 4, "line": "busy"}})
                return {"result": {"state": "cancelled" if reaped.is_set() else "running"}}
            self.assertTrue(reaped.is_set())
            return {"result": {}}

        server.rpc.request = request
        with patch.object(mcp, "emit") as notify:
            start = await server.handle("tools/call", {"name": "session_selftest", "task": {},
                                                       "_meta": {"progressToken": 0}})
            task = {"taskId": start["result"]["task"]["taskId"]}
            draw = asyncio.create_task(server.handle("tools/call", {"name": "session_step"}))
            result = asyncio.create_task(server.handle("tasks/result", task))
            cancel = asyncio.create_task(server.handle("tasks/cancel", task))
            await asyncio.wait_for(cancelling.wait(), 1)
            self.assertFalse(draw.done())
            self.assertFalse(result.done())
            self.assertIsNotNone(server.gpu.file)
            self.assertEqual((await server.handle("tasks/get", task))["result"]["statusMessage"], "busy")
            progress = notify.call_args.args[0]["params"]
            self.assertEqual(progress["progressToken"], 0)
            self.assertEqual(progress["_meta"][mcp.RELATED], task)
            listed = await server.handle("tasks/list", {})
            self.assertEqual(listed["result"]["tasks"][0]["taskId"], task["taskId"])
            reaped.set()
            await asyncio.wait_for(asyncio.gather(draw, cancel, result), 2)
            self.assertEqual(cancel.result()["result"]["status"], "cancelled")
            self.assertTrue(result.result()["result"]["isError"])
            self.assertFalse(draw.result()["result"]["isError"])
            self.assertIsNone(server.gpu.file)
