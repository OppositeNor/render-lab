"""Stdio MCP adapter for a private Render Lab session and standalone commands."""

import argparse
import asyncio
import base64
from dataclasses import dataclass, field
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any, Awaitable, BinaryIO, Callable
from uuid import uuid4

Object = dict[str, Any]
# 2025-03-26 requires receiving JSON-RPC batches. This loop handles single messages.
VERSIONS = ("2025-11-25", "2025-06-18", "2024-11-05")
JOBS = {"experiment", "selftest"}
PRIVATE = {"read": {"format"}, "experiment": {"out"}, "selftest": {"workDir", "ffmpeg"}}
QUERIES = {
    "query_layout": ("Check Rust records against WGSL layouts.", "layout", "--json"),
    "query_values": ("List the investigation's values.", "values", "--json"),
    "query_graph": ("Describe the investigation's render graph.", "graph", "--json"),
    "check_scripts": ("Check the investigation's scripts and hooks.", "script", "check"),
}
RELATED = "io.modelcontextprotocol/related-task"


def encode(value: object) -> str:
    return json.dumps(value, allow_nan=False, separators=(",", ":"))


def emit(message: Object) -> None:
    print(encode({"jsonrpc": "2.0", **message}), flush=True)


def content(value: object, failed: bool = False) -> Object:
    result = {"content": [{"type": "text", "text": encode(value)}], "isError": failed}
    if isinstance(value, dict) and not failed:
        result["structuredContent"] = value
    return result


def image(metadata: Object, data: str) -> Object:
    response = content(metadata)
    response["content"].append({"type": "image", "mimeType": "image/png", "data": data})
    return response


def error(code: int, message: str) -> Object:
    return {"error": {"code": code, "message": message}}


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
        self.env = dict(os.environ, RENDER_LAB_ROOT=str(root if root.is_dir() else output))
        self.timeout = 120

    def directory(self) -> Path:
        return Path(tempfile.mkdtemp(dir=self.output))

    async def cli(self, *args: str, text: bool = False) -> Any:
        try:
            child = await asyncio.to_thread(
                subprocess.run, [self.binary, *args], env=self.env, stdin=subprocess.DEVNULL,
                capture_output=True, timeout=self.timeout,
            )
        except subprocess.TimeoutExpired:
            raise RuntimeError(f"render-lab timed out after {self.timeout}s") from None
        if child.returncode:
            detail = child.stderr.decode("utf-8", "replace")[-4096:]
            raise RuntimeError(f"render-lab exited {child.returncode}: {detail}")
        return child.stdout.decode("utf-8") if text else json.loads(child.stdout)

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
        package = args["package"]
        if name == "snapshot":
            page = args["page"]
            if not isinstance(page, str) or not (
                page in {"title", "fields", "packages", "starting", "loading", "select", "select-knowledge"}
                or page.split(":", 1)[0].split("@", 1)[0] == "viewer"
                or (page.startswith("viewer-") and not page.startswith("viewer-remote"))
            ):
                raise ValueError("Expected a local offscreen page, such as viewer or viewer-graph")
            png = self.directory() / "snapshot.png"
            await self.cli("--package", package, "home", "--snapshot", str(png), "--page", page, text=True)
            return image({"path": str(png)}, base64.b64encode(png.read_bytes()).decode("ascii"))
        _, *command = QUERIES[name]
        return content(await self.cli("--package", package, *command, text=name == "check_scripts"))


class Rpc:
    def __init__(self, lab: Lab) -> None:
        self.lab = lab
        self.process: subprocess.Popen[bytes] | None = None
        self.sequence = 0
        self.lock = asyncio.Lock()
        self.stamp: int | None = None
        self.notify: Callable[[Object], None] | None = None

    def alive(self) -> bool:
        return self.process is not None and self.process.poll() is None

    async def start(self, stamp: int) -> None:
        await self.close()
        self.process = subprocess.Popen(
            [self.lab.binary, "rpc"], env=self.lab.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
        )
        self.stamp = stamp

    async def request(self, method: str, params: Object) -> Object:
        process = self.process
        async with self.lock:
            if not process or process is not self.process or not process.stdin or not process.stdout:
                raise RuntimeError("Render Lab RPC is not running")
            self.sequence += 1
            message = {"jsonrpc": "2.0", "id": self.sequence, "method": method, "params": params}
            process.stdin.write((encode(message) + "\n").encode())
            process.stdin.flush()
            while line := await asyncio.to_thread(process.stdout.readline):
                reply = json.loads(line)
                if "id" not in reply:
                    if self.notify:
                        self.notify(reply)
                    continue
                if reply["id"] != self.sequence:
                    raise RuntimeError("Unexpected Render Lab RPC response ID")
                return reply
            raise RuntimeError("Render Lab RPC stopped")

    async def close(self) -> None:
        process, self.process = self.process, None
        if process:
            try:
                await asyncio.to_thread(process.communicate, timeout=5)
            except subprocess.TimeoutExpired:
                process.kill()
                await asyncio.to_thread(process.communicate)


def catalog(methods: list[Object], tasks: bool) -> tuple[dict[str, Object], dict[str, str]]:
    tools: dict[str, Object] = {}
    rpc = {}

    def add(name: str, description: str, schema: Object) -> None:
        if name in tools:
            raise ValueError(f"Duplicate tool {name}")
        tools[name] = {"name": name, "description": description, "inputSchema": schema}

    def cli(name: str, description: str, *keys: str) -> None:
        add(name, description, {"type": "object", "additionalProperties": False,
                                "properties": {key: {"type": "string"} for key in keys},
                                "required": list(keys)})

    cli("status", "Report the lab root, binary, modification time and RPC health.")
    cli("list_investigations", "List installed investigation packages, paths and titles.")
    cli("packages", "List all packages and their loading status.")
    cli("snapshot", "Render a local offscreen page such as viewer:<demo> or viewer-graph.", "package", "page")
    for name, (description, *_) in QUERIES.items():
        cli(name, description, "package")
    for method in methods:
        if not method["available"]:
            continue
        key = method["name"]
        name = "session_" + key.replace(".", "_")
        schema = method["params"]
        for hidden in PRIVATE.get(key, ()):
            schema["properties"].pop(hidden, None)
        description = method["description"]
        if method["needsSession"]:
            description += " Call session_open first."
        if key == "read":
            description = "Return a PNG image of the requested target. Call session_open first."
        add(name, description, schema)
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


class Server:
    def __init__(self, lab: Lab) -> None:
        self.lab = lab
        self.rpc = Rpc(lab)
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
        self.closing = False
        self.waiters: set[asyncio.Task[object]] = set()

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
            raise RuntimeError(encode(reply["error"]))
        methods = reply["result"]["methods"]
        self.tools, self.methods = catalog(methods, self.version == VERSIONS[0])
        self.draws = {m["name"] for m in methods if m["draws"]}

    def status(self) -> Object:
        return content({"binary": str(self.lab.binary), "root": str(self.lab.root),
                        "mtime": self.lab.binary.stat().st_mtime, "rpcAlive": self.rpc.alive()})

    async def watch(self, job: Job) -> None:
        self.rpc.notify = job.progress
        try:
            while True:
                if self.closing:
                    await self.rpc.request("job.cancel", {"id": job.number})
                reply = await self.rpc.request("job.status", {"id": job.number})
                if "error" in reply:
                    raise RuntimeError(encode(reply["error"]))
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
            return error(-32602, "Unknown task")
        if method == "tasks/cancel":
            if job.done.is_set():
                return error(-32602, "Task already finished")
            reply = await self.rpc.request("job.cancel", {"id": job.number})
            if "error" in reply:
                return error(-32603, encode(reply["error"]))
            await job.done.wait()
            if job.status != "cancelled":
                # The child may have exited between the status check and the cancellation.
                return error(-32602, "Task already finished")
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
        if self.closing:
            raise RuntimeError("MCP input closed")
        current = asyncio.current_task()
        assert current is not None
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
            return error(-32602, "Expected a listed tool name and an arguments object")
        key = self.methods.get(name)
        if "task" in params:
            if key not in JOBS or self.version != VERSIONS[0]:
                return error(-32601, "Tool does not support tasks")
            if not isinstance(params["task"], dict):
                return error(-32602, "Expected a task object")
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
            if self.closing:
                raise RuntimeError("MCP input closed")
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
                return error(-32602, "Expected protocolVersion")
            self.version = version if version in VERSIONS else VERSIONS[0]
            capabilities: Object = {"tools": {}}
            if self.version == VERSIONS[0]:
                capabilities["tasks"] = {"list": {}, "cancel": {}, "requests": {"tools": {"call": {}}}}
            return {"result": {
                "protocolVersion": self.version, "capabilities": capabilities,
                "serverInfo": {"name": "render-lab", "version": os.environ.get("RENDER_LAB_VERSION", "dev")},
            }}
        if not self.ready:
            return error(-32600, "Complete initialization first")
        if method in ("tasks/list", "tasks/get", "tasks/result", "tasks/cancel") and self.version == VERSIONS[0]:
            return await self.task(method, params)
        if method not in ("tools/list", "tools/call"):
            return error(-32601, "Unknown method")
        if not isinstance(params.get("_meta", {}), dict):
            return error(-32602, "Expected a metadata object")
        name = params.get("name")
        if method == "tools/call" and "task" not in params:
            # A queued draw must never keep the caller from stopping the job ahead of it.
            busy = self.queue.locked() or (self.monitor and not self.monitor.done())
            stopped = self.rpc.stamp is not None and not self.rpc.alive()
            if name == "status" and params.get("arguments", {}) == {} and (busy or stopped):
                return {"result": self.status()}
        try:
            reply = await self.execute(method, params)
            if self.version == "2024-11-05":
                reply.get("result", {}).pop("structuredContent", None)
            return reply
        except (RuntimeError, OSError, ValueError) as exc:
            if method == "tools/call":
                return {"result": content(str(exc), True)}
            raise

    async def respond(self, line: bytes) -> Object | None:
        response: Object = {"id": None}
        try:
            request = json.loads(line.decode("utf-8"))
        except (ValueError, RecursionError):
            return response | error(-32700, "Invalid JSON")
        if not isinstance(request, dict) or request.get("jsonrpc") != "2.0":
            return response | error(-32600, "Invalid request")
        method = request.get("method")
        if not isinstance(method, str):
            return response | error(-32600, "Expected a method")
        if "id" not in request:
            if method == "notifications/initialized" and self.version:
                self.ready = True
            return None
        if type(request["id"]) not in (int, str):
            return response | error(-32600, "Expected an integer or string ID")
        response["id"] = request["id"]
        params = request.get("params", {})
        if not isinstance(params, dict):
            return response | error(-32602, "Expected an object")
        try:
            return response | await self.handle(method, params)
        except (RuntimeError, OSError, ValueError, RecursionError) as exc:
            return response | error(-32603, str(exc))

    async def send(self, line: bytes) -> None:
        response = await self.respond(line)
        if response is not None and not self.closing:
            emit(response)

    async def run(self) -> None:
        pending: set[asyncio.Task[None]] = set()
        try:
            while line := await asyncio.to_thread(sys.stdin.buffer.readline):
                request = asyncio.create_task(self.send(line))
                pending.add(request)
                request.add_done_callback(pending.discard)
            self.closing = True
            for waiter in self.waiters:
                waiter.cancel()
            if pending:
                await asyncio.wait(pending)
            if self.monitor:
                await self.monitor
        finally:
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
