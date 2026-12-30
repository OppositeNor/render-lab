"""Stdio MCP adapter for a private Render Lab session and standalone commands."""

import argparse
import asyncio
import base64
from dataclasses import dataclass, field
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import threading
from functools import partial
from typing import Any, Awaitable, BinaryIO, Callable
from uuid import uuid4

# The isolated Python launcher omits the script directory from the import path.
spec = importlib.util.spec_from_file_location("mcp_utils", Path(__file__).with_name("mcp_utils.py"))
assert spec and spec.loader
utils = importlib.util.module_from_spec(spec)
spec.loader.exec_module(utils)

Object = utils.Object
SHUTDOWN_GRACE = 3.0
JOBS = {"experiment", "selftest"}
PRIVATE = {"experiment": ("out",), "selftest": ("workDir", "ffmpeg")}
QUERIES = {
    "query_layout": ("Check Rust records against WGSL layouts.", "layout", "--json"),
    "query_values": ("List the investigation's values.", "values", "--json"),
    "query_graph": ("Describe the investigation's render graph.", "graph", "--json"),
    "check_scripts": ("Check the investigation's scripts and hooks.", "script", "check"),
}
RELATED = "io.modelcontextprotocol/related-task"


def emit(message: Object) -> None:
    print(utils.encode({"jsonrpc": "2.0", **message}), flush=True)


def content(value: object, failed: bool = False) -> Object:
    result = utils.content(value, failed)
    if isinstance(value, dict) and not failed:
        result["structuredContent"] = value
    return result


def image(metadata: Object, data: str | bytes) -> Object:
    response = content(metadata)
    response["content"].append(utils.png_block(data))
    return response


class Gpu:
    """Cargo locks this file during release builds. The video builder holds it during renders."""

    def __init__(self, root: Path) -> None:
        if (root / "Cargo.toml").is_file():
            self.path = root / "target/release/.cargo-lock"
        else:
            # Installed binaries can name a checkout that only existed on the build machine.
            self.path = Path.home() / ".cache/render-lab/gpu.lock"
        self.file: BinaryIO | None = None

    async def acquire(self) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        handle = self.path.open("a+b")
        try:
            while True:
                try:
                    if os.name == "nt":
                        import msvcrt
                        handle.seek(0)
                        msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
                    else:
                        import fcntl
                        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    self.file = handle
                    return
                except (BlockingIOError, PermissionError):
                    await asyncio.sleep(0.1)
        except BaseException:
            handle.close()
            raise

    def release(self) -> None:
        if self.file:
            self.file.close()
            self.file = None


class Lab:
    def __init__(self, root: Path, binary: Path, output: Path) -> None:
        self.root = root
        self.binary = binary
        self.output = output
        # Keep a packaged self-test's report writable when the build machine's root is absent.
        self.env = dict(os.environ, RENDER_LAB_ROOT=str(root if root.is_dir() else output), RENDER_LAB_BIN=str(binary))
        self.timeout = 120

    def directory(self) -> Path:
        return Path(tempfile.mkdtemp(dir=self.output))

    async def cli(self, *args: str, package: str | None = None, text: bool = False) -> Any:
        output = await asyncio.to_thread(utils.cli, *args, package=package, timeout=self.timeout, env=self.env)
        return output if text else json.loads(output)

    async def investigations(self) -> list[Object]:
        rows = []
        for line in (await self.cli("--list", text=True)).splitlines():
            if line and line != "no investigation is installed":
                package, path, title = line.split(None, 2)
                rows.append({"package": package, "path": path, "title": title})
        return rows

    async def validate(self, package: object) -> None:
        if not isinstance(package, str) or not package or package.startswith("-"):
            raise ValueError("Expected a package string")
        matches = [row for row in await self.investigations()
                   if package in (row["package"], f"{row['package']}:{row['path']}")]
        if len(matches) != 1:
            raise ValueError(f"Unknown or ambiguous package {package!r}. See list_investigations.")

    async def standalone(self, name: str, args: Object) -> Object:
        if name == "list_investigations":
            return content(await self.investigations())
        if name == "packages":
            return content(await self.cli("packages", "--json"))
        if name == "snapshot":
            render = partial(utils.snapshot, self.output, **args, env=self.env)
            worker = asyncio.get_running_loop().run_in_executor(None, render)
            try:
                png = await asyncio.shield(worker)
            except asyncio.CancelledError:
                # Cancelling the request cannot stop subprocess.run. Keep the GPU until it reaps the child.
                await worker
                raise
            return image({"path": str(png)}, png.read_bytes())
        _, *command = QUERIES[name]
        return content(await self.cli(*command, package=args["package"], text=name == "check_scripts"))


class AsyncRpc:
    """Serialize calls to the shared client and deliver progress on the event loop."""

    def __init__(self, lab: Lab) -> None:
        self.lab = lab
        self.client: utils.Rpc | None = None
        self.lock = asyncio.Lock()
        self.stamp: int | None = None
        self.notify: Callable[[Object], None] | None = None
        self.waiting = False
        self.closing = False
        self.reaping: asyncio.Task[None] | None = None

    def begin_shutdown(self) -> None:
        self.closing = True
        if self.waiting and self.client:
            # The read holds the RPC lock until the private child replies or exits.
            self.client.process.terminate()

    def force_stop(self) -> None:
        if self.client and self.client.process.poll() is None:
            # A stalled request holds the lock. Killing its child unblocks the reader.
            self.reaping = asyncio.create_task(asyncio.to_thread(self.client.force_stop))

    def alive(self) -> bool:
        return self.client is not None and self.client.process.poll() is None

    async def start(self, stamp: int) -> None:
        await self.close()
        if self.closing:
            raise RuntimeError("MCP input closed")
        self.client = utils.Rpc(self.lab.env)
        self.stamp = stamp

    async def request(self, method: str, params: Object) -> Object:
        client = self.client
        async with self.lock:
            if self.closing and method == "wait":
                raise RuntimeError("MCP input closed")
            if client is None or client is not self.client:
                raise RuntimeError("Render Lab RPC is not running")
            # Deliver each poll's notifications on the event loop before publishing its reply.
            notify = self.notify
            notes: list[Object] = []
            self.waiting = method == "wait"
            try:
                reply = await asyncio.to_thread(client.request, method, params, notes.append if notify else None)
            finally:
                self.waiting = False
                if self.reaping:
                    # The caller may release the GPU as soon as this request returns.
                    await self.reaping
            if notify:
                for note in notes:
                    notify(note)
            return reply

    async def close(self) -> None:
        async with self.lock:
            if self.reaping:
                await self.reaping
            client, self.client = self.client, None
            if client:
                await asyncio.to_thread(client.close)


def catalog(methods: list[Object], tasks: bool) -> tuple[dict[str, Object], dict[str, str]]:
    tools: dict[str, Object] = {}
    rpc = {}

    def cli(name: str, description: str, *keys: str) -> None:
        schema = utils.parameters(list(keys), **{key: {"type": "string"} for key in keys})
        utils.add_tool(tools, name, description, schema)

    cli("status", "Report the lab root, binary, modification time and RPC health.")
    cli("list_investigations", "List installed investigation packages, paths and titles.")
    cli("packages", "List all packages and their loading status.")
    size = {"type": "integer", "minimum": 64, "maximum": 8192}
    snapshot = utils.parameters(["page"], page={"type": "string"}, package={"type": "string"},
                                width=size, height=size)
    utils.add_tool(tools, "snapshot", "Render a local offscreen page such as viewer:<demo> or viewer-graph.", snapshot)
    for name, (description, *_) in QUERIES.items():
        cli(name, description, "package")
    for method in methods:
        if not method["available"]:
            continue
        key = method["name"]
        name = "session_" + key.replace(".", "_")
        utils.add_session_tool(tools, name, method, hidden=PRIVATE.get(key, ()))
        rpc[name] = key
        if tasks and key in JOBS:
            tools[name]["execution"] = {"taskSupport": "optional"}
    return tools, rpc


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


@dataclass
class Job:
    number: int
    token: str | int | None
    public_id: int = 0
    task_id: str = ""
    created: str = field(default_factory=now)
    status: str = "working"
    message: str = ""
    count: int = 0
    updated: str = ""
    result: Object = field(default_factory=dict)
    done: asyncio.Event = field(default_factory=asyncio.Event)

    def info(self) -> Object:
        return {"taskId": self.task_id, "status": self.status, "statusMessage": self.message,
                "createdAt": self.created, "lastUpdatedAt": self.updated or self.created,
                "ttl": None, "pollInterval": 500}

    def progress(self, note: Object) -> None:
        params = note.get("params", {})
        if note.get("method") != "job.progress" or params.get("job") != self.number:
            return
        self.count += 1
        self.message = params["line"]
        self.updated = now()
        if self.token is not None:
            progress: Object = {"progressToken": self.token, "progress": self.count, "message": self.message}
            if self.task_id:
                progress["_meta"] = {RELATED: {"taskId": self.task_id}}
            emit({"method": "notifications/progress", "params": progress})


def read_input(stream: BinaryIO, loop: asyncio.AbstractEventLoop, lines: asyncio.Queue[bytes]) -> None:
    """Read a private copy of stdin so shutdown never waits for a blocked executor thread."""
    with stream:
        while not loop.is_closed():
            try:
                line = stream.readline()
            except OSError:
                # A disconnected pipe ends the session just like EOF.
                line = b""
            try:
                loop.call_soon_threadsafe(lines.put_nowait, line)
            except RuntimeError:
                # The event loop closed while the client still held the pipe open.
                return
            if not line:
                return


class Server:
    def __init__(self, lab: Lab) -> None:
        self.lab = lab
        self.rpc = AsyncRpc(lab)
        self.gpu = Gpu(lab.root)
        self.queue = asyncio.Lock()
        self.version = ""
        self.ready = False
        self.tools: dict[str, Object] = {}
        self.methods: dict[str, str] = {}
        self.draws: set[str] = set()
        self.tasks: dict[str, Job] = {}
        self.next_job = 1
        self.job_numbers: dict[int, int] = {}
        self.monitor: asyncio.Task[None] | None = None
        self.waiters: set[asyncio.Task[object]] = set()
        self.requests: dict[int | str, asyncio.Task[object]] = {}
        self.cancelled: set[asyncio.Task[object]] = set()

    async def refresh(self) -> None:
        stamp = self.lab.binary.stat().st_mtime_ns
        if self.rpc.alive() and self.rpc.stamp == stamp and self.tools:
            return
        self.tools = {}
        # Each RPC child starts numbering at one. Retire its handles before replacing it.
        self.job_numbers.clear()
        await self.rpc.start(stamp)
        reply = await self.rpc.request("describe", {})
        if "error" in reply:
            raise RuntimeError(utils.encode(reply["error"]))
        methods = reply["result"]["methods"]
        self.tools, self.methods = catalog(methods, self.version == utils.VERSIONS[0])
        self.draws = {m["name"] for m in methods if m["draws"]}

    def status(self) -> Object:
        return content({"binary": str(self.lab.binary), "root": str(self.lab.root),
                        "mtime": self.lab.binary.stat().st_mtime, "rpcAlive": self.rpc.alive()})

    async def watch(self, job: Job) -> None:
        self.rpc.notify = job.progress
        try:
            while True:
                if self.rpc.closing:
                    await self.rpc.request("job.cancel", {"id": job.number})
                reply = await self.rpc.request("job.status", {"id": job.number})
                if "error" in reply:
                    raise RuntimeError(utils.encode(reply["error"]))
                status = reply["result"]
                if status["state"] != "running":
                    job.status = {"passed": "completed", "failed": "failed", "cancelled": "cancelled"}[status["state"]]
                    job.result = content(status | {"id": job.public_id}, job.status != "completed")
                    break
                await asyncio.sleep(0.2)
        except (RuntimeError, OSError, ValueError) as exc:
            # Closing the owning session also stops its children if we lost contact.
            await self.rpc.close()
            job.status = "failed"
            job.result = content(str(exc), True)
        finally:
            job.updated = now()
            job.done.set()
            self.rpc.notify = None
            self.gpu.release()

    async def task(self, method: str, params: Object) -> Object:
        if method == "tasks/list":
            return {"result": {"tasks": [job.info() for job in self.tasks.values()]}}
        key = params.get("taskId")
        job = self.tasks.get(key) if isinstance(key, str) else None
        if not job:
            return utils.error(-32602, "Unknown task")
        if method == "tasks/cancel":
            if job.done.is_set():
                return utils.error(-32602, "Task already finished")
            reply = await self.rpc.request("job.cancel", {"id": job.number})
            if "error" in reply:
                return utils.error(-32603, utils.encode(reply["error"]))
            await job.done.wait()
            if job.status != "cancelled":
                # The child may have exited between the status check and the cancellation.
                return utils.error(-32602, "Task already finished")
        if method == "tasks/result":
            await job.done.wait()
            return {"result": job.result | {"_meta": {RELATED: {"taskId": key}}}}
        return {"result": job.info()}

    async def call(self, name: str, args: Object, params: Object) -> Object:
        key = self.methods.get(name)
        if not key:
            return await self.lab.standalone(name, args)
        if key == "read":
            args = {"maxSide": 1024, **args, "format": "png"}
        if key in JOBS:
            output = "out" if key == "experiment" else "workDir"
            args = args | {output: str(self.lab.directory())}
        if key in ("job.status", "job.cancel"):
            public_id = args.get("id")
            if type(public_id) is not int or public_id not in self.job_numbers:
                return content({"code": -32008, "message": "Unknown or expired job",
                                "data": {"kind": "unknown-job", "id": public_id}}, True)
            args = {"id": self.job_numbers[public_id]}
        reply = await self.rpc.request(key, args)
        if "error" in reply:
            return content(reply["error"], True)
        result = reply["result"]
        if key in ("job.status", "job.cancel"):
            result["id"] = public_id
        if key == "read":
            data = result.pop("data")
            png = self.lab.directory() / "read.png"
            png.write_bytes(base64.b64decode(data, validate=True))
            return image(result | {"path": str(png)}, data)
        if key in JOBS:
            job = Job(result["job"], params.get("_meta", {}).get("progressToken"), self.next_job)
            self.next_job += 1
            self.job_numbers[job.public_id] = job.number
            result["job"] = job.public_id
            self.monitor = asyncio.create_task(self.watch(job))
            if "task" in params:
                job.task_id = uuid4().hex
                self.tasks[job.task_id] = job
                return {"task": job.info(), "_meta": {RELATED: {"taskId": job.task_id}}}
        return content(result)

    async def wait_for_turn(self, acquire: Callable[[], Awaitable[object]]) -> None:
        # Only queue and lock waits can be interrupted safely. An active draw still owns its GPU.
        if self.rpc.closing:
            raise RuntimeError("MCP input closed")
        current = asyncio.current_task()
        assert current is not None
        if current in self.cancelled:
            raise asyncio.CancelledError
        self.waiters.add(current)
        try:
            await acquire()
        finally:
            self.waiters.discard(current)

    async def execute(self, method: str, params: Object) -> Object:
        control = method == "tools/call" and params.get("name") in ("session_job_status", "session_job_cancel")
        if self.monitor and not self.monitor.done() and control:
            return await self.invoke(params)
        await self.wait_for_turn(self.queue.acquire)
        try:
            if self.monitor:
                if control and not self.monitor.done():
                    return await self.invoke(params)
                await self.wait_for_turn(lambda: asyncio.shield(self.monitor))
                self.monitor = None
            await self.refresh()
            if method == "tools/list":
                return {"result": {"tools": list(self.tools.values())}}
            return await self.invoke(params)
        finally:
            self.queue.release()

    async def invoke(self, params: Object) -> Object:
        name, args = params.get("name"), params.get("arguments", {})
        if not isinstance(name, str) or name not in self.tools or not isinstance(args, dict):
            return utils.error(-32602, "Expected a listed tool name and an arguments object")
        key = self.methods.get(name)
        if "task" in params:
            if key not in JOBS or self.version != utils.VERSIONS[0]:
                return utils.error(-32601, "Tool does not support tasks")
            if not isinstance(params["task"], dict):
                return utils.error(-32602, "Expected a task object")
        schema = self.tools[name]["inputSchema"]
        if extra := args.keys() - schema["properties"].keys():
            return {"result": content(f"Unknown argument: {min(extra)}", True)}
        if not key and (missing := set(schema["required"]) - args.keys()):
            return {"result": content(f"Missing argument: {min(missing)}", True)}
        if name == "status":
            return {"result": self.status()}
        gpu = key in self.draws or key in JOBS or name == "snapshot"
        if gpu:
            await self.wait_for_turn(self.gpu.acquire)
        try:
            if gpu:
                # A build may have replaced the binary while we waited for Cargo.
                await self.refresh()
                tool = self.tools.get(name)
                if not tool or self.methods.get(name) != key or tool["inputSchema"] != schema:
                    return {"result": content(f"{name} changed or disappeared. Refresh tools/list.", True)}
            if "package" in args:
                await self.lab.validate(args["package"])
            if self.rpc.closing:
                raise RuntimeError("MCP input closed")
            if asyncio.current_task() in self.cancelled:
                # Cancellation may have arrived during catalog refresh or package validation.
                raise asyncio.CancelledError
            return {"result": await self.call(name, args, params)}
        finally:
            if gpu and not self.monitor:
                self.gpu.release()

    async def handle(self, method: str, params: Object) -> Object:
        if method == "ping":
            return {"result": {}}
        if method == "initialize" and not self.version:
            version = params.get("protocolVersion")
            if not isinstance(version, str):
                return utils.error(-32602, "Expected protocolVersion")
            self.version = utils.negotiate(version)
            capabilities: Object = {"tools": {}}
            if self.version == utils.VERSIONS[0]:
                capabilities["tasks"] = {"list": {}, "cancel": {}, "requests": {"tools": {"call": {}}}}
            return {"result": {
                "protocolVersion": self.version, "capabilities": capabilities,
                "serverInfo": {"name": "render-lab", "version": os.environ.get("RENDER_LAB_VERSION", "dev")},
            }}
        if not self.ready:
            return utils.error(-32600, "Complete initialization first")
        if method in ("tasks/list", "tasks/get", "tasks/result", "tasks/cancel") and self.version == utils.VERSIONS[0]:
            return await self.task(method, params)
        if method not in ("tools/list", "tools/call"):
            return utils.error(-32601, "Unknown method")
        if not isinstance(params.get("_meta", {}), dict):
            return utils.error(-32602, "Expected a metadata object")
        status = (method == "tools/call" and params.get("name") == "status"
                  and "task" not in params and params.get("arguments", {}) == {})
        try:
            busy = self.queue.locked() or (self.monitor and not self.monitor.done())
            stopped = self.rpc.stamp is not None and not self.rpc.alive()
            if status and (busy or stopped):
                # Keep status responsive while a draw holds the queue.
                reply = {"result": self.status()}
            else:
                reply = await self.execute(method, params)
            if self.version == "2024-11-05":
                reply.get("result", {}).pop("structuredContent", None)
            return reply
        except (RuntimeError, OSError, ValueError) as exc:
            if method == "tools/call":
                return {"result": content(str(exc), True)}
            raise

    async def respond(self, line: bytes) -> Object | None:
        request = utils.parse(line)
        if "method" not in request:
            return request
        method = request["method"]
        params = request.get("params", {})
        if "id" not in request:
            if method == "notifications/initialized" and self.version:
                self.ready = True
            elif method == "notifications/cancelled" and isinstance(params, dict):
                target = params.get("requestId")
                task = self.requests.get(target) if type(target) in (int, str) else None
                if task:
                    # Interrupt only queue and lock waits. Active draws retain ownership until completion.
                    self.cancelled.add(task)
                    if task in self.waiters:
                        task.cancel()
            return None
        key = request["id"]
        response = {"id": key}
        if key in self.requests:
            return response | utils.error(-32600, "Request ID already in use")
        current = asyncio.current_task()
        assert current is not None
        self.requests[key] = current
        try:
            return response | await self.handle(method, params)
        except asyncio.CancelledError:
            if current not in self.cancelled:
                raise
            return None
        except (RuntimeError, OSError, ValueError, RecursionError) as exc:
            return response | utils.error(-32603, str(exc))
        finally:
            del self.requests[key]
            self.cancelled.discard(current)

    async def send(self, line: bytes) -> None:
        response = await self.respond(line)
        if response is not None and not self.rpc.closing:
            emit(response)

    async def run(self) -> None:
        pending: set[asyncio.Task[None]] = set()
        lines: asyncio.Queue[bytes] = asyncio.Queue()
        stream = os.fdopen(os.dup(sys.stdin.fileno()), "rb")
        threading.Thread(target=read_input, args=(stream, asyncio.get_running_loop(), lines), daemon=True).start()
        try:
            while line := await lines.get():
                request = asyncio.create_task(self.send(line))
                pending.add(request)
                request.add_done_callback(pending.discard)
        finally:
            self.rpc.begin_shutdown()
            for waiter in self.waiters:
                waiter.cancel()
            # Give the monitor time to cancel jobs, even when the last request starts a new monitor.
            deadline = asyncio.get_running_loop().call_later(SHUTDOWN_GRACE, self.rpc.force_stop)
            try:
                if pending:
                    await asyncio.wait(pending)
                if self.monitor:
                    await self.monitor
            finally:
                deadline.cancel()
                await self.rpc.close()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=os.environ.get("RENDER_LAB_ROOT", Path(__file__).resolve().parents[3]))
    root = parser.parse_args().root.resolve()
    binary = root / "target/release" / ("render-lab.exe" if os.name == "nt" else "render-lab")
    with tempfile.TemporaryDirectory(prefix="render-lab-") as output:
        lab = Lab(root, Path(os.environ.get("RENDER_LAB_BIN", binary)).resolve(), Path(output))
        asyncio.run(Server(lab).run())


if __name__ == "__main__":
    main()
