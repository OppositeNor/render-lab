"""Shared stdio, RPC and offscreen helpers for Render Lab MCP tools."""

import base64
from collections.abc import Iterator
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import tempfile
import time
from typing import Any, Callable

Object = dict[str, Any]
# 2025-03-26 requires receiving JSON-RPC batches; this loop handles single messages.
VERSIONS = ("2025-11-25", "2025-06-18", "2024-11-05")


def negotiate(version: str) -> str:
    return version if version in VERSIONS else VERSIONS[0]


def encode(value: object) -> str:
    return json.dumps(value, allow_nan=False, separators=(",", ":"))


def live_pids(session: int) -> Iterator[int]:
    """Skip zombies, which have exited and are waiting for their parent or the system to reap them."""
    if Path("/proc/self/stat").is_file():
        # Linux exposes the state just after the parenthesized process name, even without ps installed.
        for path in Path("/proc").glob("[0-9]*"):
            try:
                pid = int(path.name)
                if os.getsid(pid) != session:
                    continue
                state = (path / "stat").read_bytes().rpartition(b") ")[2]
                if not state.startswith(b"Z"):
                    yield pid
            except (FileNotFoundError, PermissionError, ProcessLookupError):
                continue
    else:
        rows = subprocess.check_output(["ps", "-A", "-o", "pid=,stat="], env={"PATH": os.defpath}, timeout=3)
        for row in rows.splitlines():
            pid, state = row.split()
            try:
                if not state.startswith(b"Z") and os.getsid(int(pid)) == session:
                    yield int(pid)
            except (ProcessLookupError, PermissionError):
                continue


def stop_session(session: int) -> None:
    """Stop the private RPC session's jobs, including groups started by a job."""
    while True:
        found = False
        for pid in live_pids(session):
            try:
                group = os.getpgid(pid)
                if group <= 0 or os.getsid(pid) != session:
                    continue
            except (ProcessLookupError, PermissionError):
                continue
            found = True
            try:
                os.killpg(group, signal.SIGKILL)
            except ProcessLookupError:
                pass
        if not found:
            return
        time.sleep(0.01)


class Rpc:
    def __init__(self, env: dict[str, str] | None = None) -> None:
        self.process = subprocess.Popen(
            [(env if env is not None else os.environ)["RENDER_LAB_BIN"], "rpc"], env=env,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
            start_new_session=os.name == "posix",
        )
        self.sequence = 0

    def request(self, method: str, params: Object, notify: Callable[[Object], None] | None = None) -> Object:
        self.sequence += 1
        message = {"jsonrpc": "2.0", "id": self.sequence, "method": method, "params": params}
        assert self.process.stdin and self.process.stdout
        print(encode(message), file=self.process.stdin, flush=True)
        for line in self.process.stdout:
            reply = json.loads(line)
            if "id" not in reply:
                if notify:
                    notify(reply)
                continue
            if reply["id"] != self.sequence:
                raise RuntimeError("Unexpected Render Lab RPC response ID")
            return reply
        raise RuntimeError("Render Lab RPC stopped. Restart the MCP server.")

    def alive(self) -> bool:
        if os.name != "posix":
            return self.process.poll() is None
        if self.process.returncode is not None:
            return False
        # Leave an exited leader waitable so its session ID stays reserved through cleanup.
        if hasattr(os, "waitid") and hasattr(os, "WNOWAIT"):
            return os.waitid(os.P_PID, self.process.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is None
        return self.process.pid in live_pids(self.process.pid)

    def force_stop(self) -> None:
        if self.process.returncode is not None:
            return
        try:
            if os.name == "posix":
                # Popen.kill() can reap a crashed leader before its separate job groups are stopped.
                try:
                    os.kill(self.process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                stop_session(self.process.pid)
            else:
                self.process.kill()
        finally:
            self.process.wait()

    def close(self) -> None:
        if os.name == "posix":
            # Allow a healthy RPC to close on EOF, then stop any jobs orphaned by a crash.
            assert self.process.stdin
            try:
                self.process.stdin.close()
            except BrokenPipeError:
                pass
            deadline = time.monotonic() + 3
            while self.alive() and time.monotonic() < deadline:
                time.sleep(0.01)
            self.force_stop()
            assert self.process.stdout
            self.process.stdout.close()
            return
        try:
            self.process.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            self.force_stop()
            self.process.communicate()


def content(value: object, failed: bool = False) -> Object:
    result: Object = {"content": [{"type": "text", "text": encode(value)}], "isError": failed}
    if isinstance(value, dict) and not failed:
        result["structuredContent"] = value
    return result


def png_block(data: bytes | str) -> Object:
    """RPC supplies base64 already. Standalone tools read bytes from disk."""
    if isinstance(data, bytes):
        data = base64.b64encode(data).decode("ascii")
    return {"type": "image", "mimeType": "image/png", "data": data}


def parameters(required: list[str], **properties: Object) -> Object:
    return {"type": "object", "properties": properties, "required": required, "additionalProperties": False}


def add_tool(tools: dict[str, Object], name: str, description: str, schema: Object) -> None:
    if name in tools:
        raise ValueError(f"Duplicate tool {name}")
    tools[name] = {"name": name, "description": description, "inputSchema": schema}


def add_session_tool(tools: dict[str, Object], name: str, method: Object, *,
                     hidden: tuple[str, ...] = ()) -> None:
    schema = method["params"]
    description = method["description"]
    if method["needsSession"]:
        description += " Call session_open first."
    if method["name"] == "read":
        hidden = (*hidden, "format")
        description = "Return a PNG image of the requested target. Call session_open first."
    if hidden:
        # Keep describe intact so the same schema can build another catalog.
        properties = {k: v for k, v in schema["properties"].items() if k not in hidden}
        schema = {**schema, "properties": properties}
    add_tool(tools, name, description, schema)


def run_cli(*args: str, package: str | None = None, timeout: float = 120,
            env: dict[str, str] | None = None, stdin: bytes | None = None) -> subprocess.CompletedProcess[bytes]:
    """Keep stdout for commands that report findings even on a nonzero exit."""
    command = [(env if env is not None else os.environ)["RENDER_LAB_BIN"]]
    if package is not None:
        if not isinstance(package, str) or not package or package.startswith("-"):
            raise ValueError("Expected a package name")
        command.extend(["--package", package])
    try:
        return subprocess.run(
            [*command, *args], env=env, stdin=subprocess.DEVNULL if stdin is None else None,
            input=stdin, capture_output=True, timeout=timeout,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(f"Render Lab timed out after {timeout}s") from exc


def cli(*args: str, package: str | None = None, timeout: float = 120,
        env: dict[str, str] | None = None, stdin: bytes | None = None) -> str:
    child = run_cli(*args, package=package, timeout=timeout, env=env, stdin=stdin)
    return cli_output(child, *args)


# The loader logs unavailable packages and libraries even when the requested operation succeeds.
# A TOML refusal can include a source excerpt and its explanation on the following lines.
PACKAGE_NOTICE = re.compile(
    r"^packages: (?:"
    r"built .+"
    r"|`[^`\n]+` was refused: (?:.*TOML parse error at line \d+, column \d+\n(?:[ \d]*\|.*\n)+.+|.+)"
    r"|`[a-z0-9_]+`'s library waits: .+"
    r"|.*[/\\]manifest\.toml(?: waits: .+|: library .+: .+|: imports `[a-z0-9_]+`, whose library was not loaded: .+)"
    r")$", re.MULTILINE,
)


def cli_output(child: subprocess.CompletedProcess[bytes], *args: str) -> str:
    """Check exit status and diagnostics after a feature has inspected the raw report."""
    if child.returncode:
        detail = child.stderr[-4096:].decode("utf-8", "replace").strip()
        raise RuntimeError(f"Render Lab exited with {child.returncode}: {detail}")
    stderr = child.stderr.decode("utf-8", "replace").replace("\r\n", "\n")
    snapshot = args[2] if args[:2] == ("home", "--snapshot") and len(args) > 2 else None
    diagnostics = []
    for line in PACKAGE_NOTICE.sub("", stderr).splitlines():
        if snapshot and f": {snapshot} " in line:
            continue
        if line.strip():
            diagnostics.append(line)
    if diagnostics:
        raise RuntimeError("Render Lab diagnostic: " + "\n".join(diagnostics)[-4096:])
    return child.stdout.decode("utf-8")


def snapshot(root: Path, page: str, package: str | None = None, *,
             width: int | None = None, height: int | None = None,
             env: dict[str, str] | None = None) -> Path:
    """Keep each original in its own directory under the caller's temporary root."""
    if not isinstance(page, str) or not page or page.startswith(("-", "viewer-remote")) or page == "select-download-install":
        raise ValueError("Expected a local offscreen page")
    options = []
    for key, size in (("--width", width), ("--height", height)):
        if size is not None:
            if type(size) is not int or not 64 <= size <= 8192:
                raise ValueError(f"Expected {key} between 64 and 8192")
            options.extend([key, str(size)])
    path = Path(tempfile.mkdtemp(dir=root)) / "snapshot.png"
    try:
        cli("home", "--snapshot", str(path), "--page", page, *options, package=package, env=env)
        if not path.is_file():
            raise RuntimeError("Render Lab did not write the snapshot")
        return path
    except BaseException:
        # Remove partial output from this call and preserve the original error.
        shutil.rmtree(path.parent, ignore_errors=True)
        raise


def error(code: int, message: str) -> Object:
    return {"error": {"code": code, "message": message}}


def parse(line: bytes) -> Object:
    """Return a validated request or a JSON-RPC error ready to send."""
    response = {"jsonrpc": "2.0", "id": None}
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
        return request
    if type(request["id"]) not in (int, str):
        return response | error(-32600, "Expected an integer or string ID")
    response["id"] = request["id"]
    params = request.get("params", {})
    if not isinstance(params, dict):
        return response | error(-32602, "Expected an object")
    return request
