"""Exercise the adapter without installing packages or drawing frames."""

import asyncio
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import AsyncMock, patch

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
        self.server.version = mcp.VERSIONS[0]
        self.server.ready = True
        self.addAsyncCleanup(self.server.rpc.close)

    async def test_cli(self) -> None:
        self.lab.binary = Path(sys.executable)
        self.assertEqual(await self.lab.cli("-c", "print('[1]')"), [1])
        with self.assertRaises(json.JSONDecodeError):
            await self.lab.cli("-c", "print('bad')")
        with self.assertRaisesRegex(RuntimeError, "exited 3: detail"):
            await self.lab.cli("-c", "import sys; print('detail', file=sys.stderr); sys.exit(3)")
        self.lab.timeout = 0.1
        with self.assertRaisesRegex(RuntimeError, "timed out"):
            await self.lab.cli("-c", "import time; time.sleep(20)")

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

        def fake(command: list[str], **kwargs: object) -> subprocess.Popen[bytes]:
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
        self.server.tools, self.server.methods = mcp.catalog([], True)
        self.server.refresh = AsyncMock()
        self.lab.cli = AsyncMock(return_value="a  eng/path  Some title\n")
        for args in ({}, {"package": "-x"}, {"package": "other"}, {"package": "a", "out": "/tmp"}):
            reply = await self.server.handle("tools/call", {"name": "query_layout", "arguments": args})
            self.assertTrue(reply["result"]["isError"])
        self.lab.cli.assert_awaited_once_with("--list", text=True)
        report = {"checks": [{"matches": False}]}
        self.lab.cli.side_effect = ["a  eng/path  Some title\n", report]
        reply = await self.server.handle("tools/call", {"name": "query_layout", "arguments": {"package": "a:eng/path"}})
        self.lab.cli.assert_awaited_with("--package", "a:eng/path", "layout", "--json", text=False)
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

    async def test_job_holds_gpu_until_reaped(self) -> None:
        server = self.server
        server.refresh = AsyncMock()
        methods = [{"name": key, "params": {"properties": {}}, "description": key,
                    "available": True, "needsSession": False} for key in ("selftest", "step")]
        server.tools, server.methods = mcp.catalog(methods, True)
        server.draws = {"selftest", "step"}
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
