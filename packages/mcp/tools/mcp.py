"""Stdio MCP adapter for a private Render Lab session and standalone commands."""

import argparse
import asyncio
import base64
from dataclasses import dataclass, field
from datetime import datetime, timezone
import os
from pathlib import Path
import sys
import tempfile
import threading
from types import ModuleType
from typing import Awaitable, BinaryIO, Callable
from uuid import uuid4

if __spec__ and __spec__.parent:
    from . import features, mcp_utils as utils
else:
    # The isolated launcher omits the script directory. Resolve relative imports only beside this script.
    package = ModuleType("_render_lab_mcp")
    package.__path__ = [str(Path(__file__).resolve().parent)]
    sys.modules[package.__name__] = package
    from _render_lab_mcp import features, mcp_utils as utils

Object = utils.Object
SHUTDOWN_GRACE = 3.0
JOBS = {"experiment", "selftest"}
content = utils.content
RELATED = "io.modelcontextprotocol/related-task"


def emit(message: Object) -> None:
    print(utils.encode({"jsonrpc": "2.0", **message}), flush=True)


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
        deadline = asyncio.get_running_loop().time() + 1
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
                    if asyncio.get_running_loop().time() >= deadline:
                        raise RuntimeError("GPU busy. A build or another renderer holds the lock.") from None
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
        self.context = features.Context(output, self.env)

    def directory(self) -> Path:
        return Path(tempfile.mkdtemp(dir=self.output))

    async def validate(self, package: object) -> None:
        if not isinstance(package, str) or not package or package.startswith("-"):
            raise ValueError("Expected a package string")
        matches = [row for row in await asyncio.to_thread(self.context.investigations)
                   if package in (row["package"], f"{row['package']}:{row['path']}")]
        if not matches:
            raise ValueError(f"Render Lab --list exited successfully but found no package matching {package!r}. "
                             "See list_investigations.")
        if len(matches) > 1:
            raise ValueError(f"Ambiguous package {package!r}. Select a package:path from list_investigations.")


class AsyncRpc:
    """Serialize calls to the shared client and deliver progress on the event loop."""

    def __init__(self, lab: Lab, cancelled: set[asyncio.Task[object]]) -> None:
        self.lab = lab
        self.cancelled = cancelled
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
            self.force_stop()

    def force_stop(self) -> None:
        if self.client and self.reaping is None:
            # A stalled request holds the lock. Killing its child unblocks the reader.
            self.reaping = asyncio.create_task(asyncio.to_thread(self.client.force_stop))

    def alive(self) -> bool:
        return self.client is not None and self.client.alive()

    async def start(self, stamp: int) -> None:
        await self.close()
        if self.closing:
            raise RuntimeError("MCP input closed")
        self.client = utils.Rpc(self.lab.env)
        self.stamp = stamp

    async def request(self, method: str, params: Object) -> Object:
        client = self.client
        async with self.lock:
            if asyncio.current_task() in self.cancelled:
                # A control request can be withdrawn while a status poll holds this lock.
                raise asyncio.CancelledError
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
        self.cancelled: set[asyncio.Task[object]] = set()
        self.rpc = AsyncRpc(lab, self.cancelled)
        self.gpu = Gpu(lab.root)
        self.queue = asyncio.Lock()
        self.version = ""
        self.ready = False
        self.registry = features.Registry([], lab.env)
        self.tasks: dict[str, Job] = {}
        self.next_job = 1
        self.job_numbers: dict[int, int] = {}
        self.monitor: asyncio.Task[None] | None = None
        self.waiters: set[asyncio.Task[object]] = set()
        self.requests: dict[int | str, asyncio.Task[object]] = {}

    async def refresh(self) -> None:
        stamp = self.lab.binary.stat().st_mtime_ns
        if self.rpc.alive() and self.rpc.stamp == stamp and self.registry.tools:
            return
        self.registry = features.Registry([], self.lab.env)
        # Each RPC child starts numbering at one. Retire its handles before replacing it.
        self.job_numbers.clear()
        await self.rpc.start(stamp)
        reply = await self.rpc.request("describe", {})
        if "error" in reply:
            raise RuntimeError(utils.encode(reply["error"]))
        self.register(reply["result"]["methods"])

    def register(self, methods: list[Object]) -> None:
        registry = features.catalog(methods, env=self.lab.env)
        registry.add("status", "Report the lab root, binary, modification time and RPC health.",
                     utils.parameters([]), lambda ctx, args: self.status(), gpu=False)
        if self.version == utils.VERSIONS[0]:
            for name, route in registry.routes.items():
                if route.method in JOBS:
                    registry.tools[name]["execution"] = {"taskSupport": "optional"}
        self.registry = registry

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

    async def call(self, request: features.RpcCall, params: Object) -> Object:
        key, args = request.method, request.args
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
        if not self.registry.tools:
            # Discover routes before deciding which calls can pass a queued render.
            await self.wait_for_turn(self.queue.acquire)
            try:
                if not self.registry.tools:
                    await self.refresh()
            finally:
                self.queue.release()
        name = params.get("name")
        route = self.registry.routes.get(name) if isinstance(name, str) and method == "tools/call" else None
        if route and route.concurrent:
            return await self.invoke(params)
        control = route is not None and route.method in ("job.status", "job.cancel")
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
                return {"result": {"tools": list(self.registry.tools.values())}}
            return await self.invoke(params)
        finally:
            self.queue.release()

    async def invoke(self, params: Object) -> Object:
        name, args = params.get("name"), params.get("arguments", {})
        if not isinstance(name, str) or name not in self.registry.tools or not isinstance(args, dict):
            return utils.error(-32602, "Expected a listed tool name and an arguments object")
        route = self.registry.routes[name]
        key = route.method
        if "task" in params:
            if key not in JOBS or self.version != utils.VERSIONS[0]:
                return utils.error(-32601, "Tool does not support tasks")
            if not isinstance(params["task"], dict):
                return utils.error(-32602, "Expected a task object")
        schema = self.registry.tools[name]["inputSchema"]
        if route.handler is not None:
            # Reject malformed calls before waiting for a GPU or looking up the package.
            features.validate(args, schema, name)
        elif extra := args.keys() - schema.get("properties", {}).keys():
            return {"result": content(f"Unknown argument: {min(extra)}", True)}
        gpu = route.gpu or key in JOBS
        if gpu:
            await self.wait_for_turn(self.gpu.acquire)
        try:
            if gpu:
                # A build may have replaced the binary while we waited for Cargo.
                await self.refresh()
                tool = self.registry.tools.get(name)
                current = self.registry.routes.get(name)
                if not tool or not current or current.method != key or current.gpu != route.gpu or (
                    tool["inputSchema"] != schema
                ):
                    return {"result": content(f"{name} changed or disappeared. Refresh tools/list.", True)}
            # A concurrent check keeps its validated route across another call's RPC restart.
            registry = self.registry
            if "package" in args and "package" in schema.get("properties", {}):
                # A qualified selector always names an investigation, even for a package-wide query.
                if route.requires_investigation or ":" in args["package"]:
                    await self.lab.validate(args["package"])
            self.check_dispatch()
            result = await self.run_feature(registry, name, args)
            if isinstance(result, features.RpcCall):
                self.check_dispatch()
                result = await self.call(result, params)
            return {"result": result}
        finally:
            if gpu and not self.monitor:
                self.gpu.release()

    def check_dispatch(self) -> None:
        if self.rpc.closing:
            raise RuntimeError("MCP input closed")
        if asyncio.current_task() in self.cancelled:
            # Cancellation can arrive during package validation or a forwarded tool's preparation.
            raise asyncio.CancelledError

    async def run_feature(self, registry: features.Registry, name: str, args: Object) -> Object | features.RpcCall:
        if registry.routes[name].handler is None:
            # A direct session route only wraps its arguments in an RpcCall.
            return registry.invoke(name, args, self.lab.output)
        worker = asyncio.create_task(asyncio.to_thread(registry.invoke, name, args, self.lab.output))
        try:
            return await asyncio.shield(worker)
        except asyncio.CancelledError:
            # A synchronous handler owns the GPU until its worker exits.
            await worker
            raise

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
