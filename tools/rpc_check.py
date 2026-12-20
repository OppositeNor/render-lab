"""The `render-lab rpc` integration checks: a live session against the CLI's own stills.

    python3 tools/rpc_check.py --phase session --out /tmp/rpc-check

The checks need the release binary built (`target/release/render-lab`) and a GPU. Each phase starts one
`render-lab rpc` process, drives it over JSON-RPC on stdin/stdout, and compares what it draws with the same
binary's `home --snapshot` pages, decoded to pixels (as `tools/frame_identity.py` does). A phase's checks print
`ok` lines and the run fails on the first mismatch.

Phases: `session` (`open`/`step`/`read` draw the same frame as `viewer:<demo>`, and the viewport and error paths),
`values` (the dock's path and the camera), `inspect` (graph, perf, the inspector, raw and downscaled reads),
`reload` (shader/text/scene/script edits, broken and restored) and `jobs` (experiment/self-test progress, results,
cancellation, busy). `--all` runs them in order.

Every check is generic: the investigation, its demonstrations, and the values are read from the binary's own
`investigations`/`packages`/`values` answers. Only the reload phase edits the lab's own public English text table
(restored byte for byte), because a text change has to be visible in the frame.
"""

from __future__ import annotations

import argparse
import base64
import contextlib
import io
import re
import json
import os
import queue
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath, PureWindowsPath
from typing import Any, NoReturn

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BINARY = (
    ROOT / "target" / "release" / ("render-lab.exe" if sys.platform == "win32" else "render-lab")
)

# One JSON-RPC message or report object.
Json = dict[str, Any]


class CheckError(RuntimeError):
    """A check did not hold."""


def fail(message: str) -> NoReturn:
    raise CheckError(message)


def note(message: str) -> None:
    print(f"ok  {message}")


TRANSPORTS = ["stdio", "listen"]


def runtime_dir(env: dict[str, str], platform: str, uid: int | None) -> Path | None:
    """The folder of running labs' discovery files, as the lab finds it (`platform::dirs::runtime_dir`)."""

    # Absolute as the platform named reads paths, whichever system runs the check.
    pure = PureWindowsPath if platform == "win32" else PurePosixPath

    def absolute(name: str) -> Path | None:
        value = env.get(name)
        if value and pure(value).is_absolute():
            return Path(value)
        return None

    if platform == "win32":
        # `LOCALAPPDATA`, else the profile's `AppData\Local`.
        profile = absolute("USERPROFILE")
        local = absolute("LOCALAPPDATA") or (profile / "AppData" / "Local" if profile else None)
        return local / "render-lab" / "run" if local else None
    runtime = absolute("XDG_RUNTIME_DIR")
    if runtime:
        return runtime / "render-lab"
    if platform == "darwin":
        tmp = absolute("TMPDIR")
        return tmp / f"render-lab-{uid}" if tmp else None
    cache = absolute("XDG_CACHE_HOME") or (home / ".cache" if (home := absolute("HOME")) else None)
    return cache / "render-lab" / "run" if cache else None


def parse_discovery(text: str, pid: int) -> Json:
    """A discovery file's entry, checked: it names process `pid` and an endpoint to connect to."""
    entry = json.loads(text)
    if not isinstance(entry, dict) or entry.get("pid") != pid:
        raise ValueError(f"not the discovery file of process {pid}: {text!r}")
    for key in ("endpoint", "host", "version", "protocol", "root", "started"):
        if key not in entry:
            raise ValueError(f"a discovery file without `{key}`: {text!r}")
    if entry["protocol"] != "jsonrpc-2.0":
        raise ValueError(f"an unknown protocol {entry['protocol']!r}")
    return entry


# How the check names itself on the endpoint (`hello`).
AGENT_NAME = "rpc-check"


class Endpoint:
    """A connection to a lab's endpoint: a Unix domain socket, or a named pipe on Windows. A pipe opened by `open`
    is synchronous: a write waits behind a read in progress, so a pipe's reader reads only the bytes already there
    (`PeekNamedPipe`), never blocking in a read."""

    def __init__(self, name: str) -> None:
        self.socket: socket.socket | None = None
        self.pending = b""
        if sys.platform == "win32":
            self.pipe: Any = open(name, "r+b", buffering=0)  # noqa: SIM115 (kept open for the session)
            self.reader = self.pipe
        else:
            self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            self.socket.connect(name)
            self.reader = self.socket.makefile("rb")
            self.pipe = None
        self.lock = threading.Lock()

    def write(self, line: str) -> None:
        data = (line + "\n").encode("utf-8")
        with self.lock:
            if self.socket is not None:
                self.socket.sendall(data)
            else:
                self.pipe.write(data)

    def readline(self) -> bytes:
        if self.pipe is None:
            return self.reader.readline()
        return self.pipe_readline()

    def pipe_readline(self) -> bytes:
        import ctypes
        import msvcrt
        from ctypes import wintypes

        peek = ctypes.windll.kernel32.PeekNamedPipe  # type: ignore[attr-defined]
        handle = msvcrt.get_osfhandle(self.pipe.fileno())  # type: ignore[attr-defined]
        while b"\n" not in self.pending:
            available = wintypes.DWORD(0)
            # A closed pipe (the lab left) fails the peek: what is left is the last line.
            if not peek(handle, None, 0, None, ctypes.byref(available), None):
                line, self.pending = self.pending, b""
                return line
            if available.value == 0:
                time.sleep(0.005)
                continue
            with self.lock:
                self.pending += os.read(self.pipe.fileno(), available.value)
        line, _, self.pending = self.pending.partition(b"\n")
        return line + b"\n"

    def close(self) -> None:
        with contextlib.suppress(OSError):
            if self.socket is not None:
                self.socket.shutdown(socket.SHUT_RDWR)
                self.socket.close()
            elif self.pipe is not None:
                self.pipe.close()


@dataclass
class Client:
    """One `render-lab rpc` process, spoken to over newline-delimited JSON-RPC: on its stdin/stdout, or (`listen`)
    on the remote endpoint its discovery file names, stdin kept open as its lifeline."""

    binary: Path
    root: Path
    timeout: float = 300.0
    transport: str = "stdio"
    headless: bool = False
    config_dir: Path = field(init=False)
    process: subprocess.Popen[str] = field(init=False)
    lines: "queue.Queue[Json | None]" = field(init=False)
    stderr: list[str] = field(init=False, default_factory=list)
    next_id: int = field(init=False, default=1)
    notifications: list[Json] = field(init=False, default_factory=list)
    endpoint: Endpoint | None = field(init=False, default=None)
    discovered: Json | None = field(init=False, default=None)
    # Every error answered in this session, as its code and `data.kind`.
    errors_seen: set[tuple[int, str]] = field(init=False, default_factory=set)
    skipped: int = field(init=False, default=0)

    def __post_init__(self) -> None:
        self.config_dir = Path(tempfile.mkdtemp(prefix="render-lab-rpc-config-"))
        env = dict(os.environ)
        env["XDG_CONFIG_HOME"] = str(self.config_dir)
        command = [str(self.binary), "--root", str(self.root), "rpc"]
        if self.transport == "listen":
            command.append("--listen")
        elif self.transport == "attach":
            # The desktop lab in a window (or headless, drawing offscreen), its remote control on whatever the
            # (fresh) settings say.
            command[-1:] = ["home", "--remote", "on"]
            if self.headless:
                command += ["--window", "headless"]
        self.process = subprocess.Popen(
            command,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            bufsize=1,
            env=env,
        )
        self.lines = queue.Queue()
        threading.Thread(target=self._read_stderr, daemon=True).start()
        if self.transport in ("listen", "attach"):
            # A lab whose endpoint cannot be reached is ended, and its settings folder removed, before the error.
            try:
                self.discovered = self._discover()
                self.endpoint = Endpoint(self.discovered["endpoint"])
                threading.Thread(target=self._read_endpoint, daemon=True).start()
                threading.Thread(target=self._drain_stdout, daemon=True).start()
                # An agent on the endpoint names itself before anything but `describe`.
                self.request("hello", {"name": AGENT_NAME})
            except BaseException:
                if self.transport == "listen":
                    self.process.terminate()
                self.close()
                raise
        else:
            threading.Thread(target=self._read_stdout, daemon=True).start()

    def _discover(self) -> Json:
        """The process's discovery file, once it has written it."""
        folder = runtime_dir(dict(os.environ), sys.platform, os.geteuid() if hasattr(os, "geteuid") else None)
        if folder is None:
            fail("no runtime folder to find the lab's discovery file in")
        path = folder / f"{self.process.pid}.json"
        deadline = time.time() + 60
        while time.time() < deadline:
            if self.process.poll() is not None:
                fail(f"the lab exited ({self.process.returncode}); stderr: {self.tail()}")
            with contextlib.suppress(OSError, ValueError):
                return parse_discovery(path.read_text(encoding="utf-8"), self.process.pid)
            time.sleep(0.05)
        fail(f"no discovery file {path} within 60 s; stderr: {self.tail()}")

    def _read_stdout(self) -> None:
        assert self.process.stdout is not None
        for line in self.process.stdout:
            self._put(line)
        self.lines.put(None)

    def _drain_stdout(self) -> None:
        """Stdout answers stdin only: a listening session's stdout stays silent, so any line there is a fault."""
        assert self.process.stdout is not None
        for line in self.process.stdout:
            if line.strip():
                self.lines.put({"invalid": f"(on stdout) {line.strip()}"})

    def _read_endpoint(self) -> None:
        assert self.endpoint is not None
        while True:
            try:
                line = self.endpoint.readline()
            except OSError:
                break
            if not line:
                break
            self._put(line.decode("utf-8"))
        self.lines.put(None)

    def _put(self, line: str) -> None:
        line = line.strip()
        if not line:
            return
        try:
            self.lines.put(json.loads(line))
        except json.JSONDecodeError:
            self.lines.put({"invalid": line})

    def _read_stderr(self) -> None:
        assert self.process.stderr is not None
        for line in self.process.stderr:
            self.stderr.append(line.rstrip())

    def send(self, message: str) -> None:
        """Writes a raw line and reads nothing (a notification)."""
        if self.endpoint is not None:
            self.endpoint.write(message)
            return
        assert self.process.stdin is not None
        self.process.stdin.write(message + "\n")
        self.process.stdin.flush()

    def raw(self, message: str) -> Json:
        """Writes a raw line, then reads the next message (an error or a notification)."""
        if self.endpoint is not None:
            self.endpoint.write(message)
            return self._next()
        assert self.process.stdin is not None
        self.process.stdin.write(message + "\n")
        self.process.stdin.flush()
        return self._next()

    def _next(self) -> Json:
        try:
            message = self.lines.get(timeout=self.timeout)
        except queue.Empty:
            fail(f"the RPC did not answer within {self.timeout:.0f} s; stderr: {self.tail()}")
        if message is None:
            fail(f"the RPC closed; stderr: {self.tail()}")
        if "invalid" in message:
            fail(f"stdout is not JSON-RPC: {message['invalid']}")
        self.record_error(message)
        return message

    def record_error(self, message: Json) -> None:
        """Notes an error answer's code and kind, from this session or a connection of its own, for
        `check_errors_described`."""
        if isinstance(message.get("error"), dict):
            error = message["error"]
            self.errors_seen.add((error.get("code"), (error.get("data") or {}).get("kind", "")))

    def check_errors_described(self) -> None:
        """Every error the session answered is one `describe` lists: its code, and its `data.kind`."""
        listed = {(entry["code"], entry["kind"]) for entry in self.request("describe")["errors"]}
        missing = sorted(self.errors_seen - listed)
        if missing:
            fail(f"errors that describe does not list (code, kind): {missing}")
        note(f"error kinds answered: {len(self.errors_seen)}, each in describe's list")

    def request(self, method: str, params: Json | None = None) -> Json:
        """Sends one request and returns its result; a JSON-RPC error is raised as a CheckError."""
        request_id = self.next_id
        self.next_id += 1
        message: Json = {"jsonrpc": "2.0", "id": request_id, "method": method}
        if params is not None:
            message["params"] = params
        error = self.raw(json.dumps(message))
        deadline = time.time() + self.timeout
        while "id" not in error or error["id"] != request_id:
            self.notifications.append(error)
            if time.time() > deadline:
                fail(f"no answer to {method} (requests still only notifications)")
            error = self._next()
        if "error" in error:
            fail(f"{method}: {json.dumps(error['error'])}")
        return error.get("result", {})

    def call(self, method: str, params: Json | None = None) -> Json:
        """Like `request`, but a JSON-RPC error comes back as `{"error": ...}`."""
        request_id = self.next_id
        self.next_id += 1
        message: Json = {"jsonrpc": "2.0", "id": request_id, "method": method}
        if params is not None:
            message["params"] = params
        answer = self.raw(json.dumps(message))
        while answer.get("id") != request_id:
            self.notifications.append(answer)
            answer = self._next()
        return answer

    def close(self) -> None:
        if self.endpoint is not None:
            self.endpoint.close()
        # The window has no lifeline: it is asked to end.
        if self.transport == "attach":
            self.process.terminate()
        if self.process.stdin is not None:
            self.process.stdin.close()
        try:
            self.process.wait(timeout=60)
        except subprocess.TimeoutExpired:
            self.process.kill()
        shutil.rmtree(self.config_dir, ignore_errors=True)

    def tail(self) -> str:
        return " | ".join(self.stderr[-8:])


def decode_png(data: bytes) -> np.ndarray:
    with Image.open(io.BytesIO(data)) as image:
        return np.asarray(image.convert("RGBA"))


def read_image(result: Json) -> np.ndarray:
    if result.get("format") != "png":
        fail(f"expected a PNG, read {result.get('format')}")
    return decode_png(base64.b64decode(result["data"]))


def read_png(path: Path) -> np.ndarray:
    with Image.open(path) as image:
        return np.asarray(image.convert("RGBA"))


def package_arg(investigation: Json) -> str:
    return f"{investigation['package']}:{investigation['path']}"


def snapshot_stem(page: str) -> str:
    """A page spec as a file name: its `?` and `=` are no file name's characters on Windows."""
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", page)


def snapshot(client: Client, investigation: Json, demo: str, out: Path) -> np.ndarray:
    """The CLI's still of `viewer:<demo>`, drawn with the client's own binary and settings environment."""
    out.mkdir(parents=True, exist_ok=True)
    png = out / f"snapshot-{snapshot_stem(demo)}.png"
    command = [
        str(client.binary),
        "--root",
        str(client.root),
        "--package",
        package_arg(investigation),
        "home",
        "--snapshot",
        str(png),
        "--page",
        f"viewer:{demo}",
    ]
    env = dict(os.environ)
    env["XDG_CONFIG_HOME"] = str(client.config_dir)
    completed = subprocess.run(
        command, capture_output=True, text=True, encoding="utf-8", timeout=600, env=env
    )
    if completed.returncode != 0 or not png.is_file():
        fail(
            f"the snapshot of {demo} failed: {completed.stderr.strip()[-800:]}"
        )
    return read_png(png)


def same(a: np.ndarray, b: np.ndarray, what: str) -> None:
    if a.shape != b.shape:
        fail(f"{what}: shape {a.shape} != {b.shape}")
    difference = int(np.count_nonzero(np.any(a != b, axis=2)))
    if difference:
        fail(f"{what}: {difference} of {a.shape[0] * a.shape[1]} pixels differ")


def run_cli(client: Client, args: list[str], timeout: float = 600.0) -> str:
    """The client's binary as a one-shot command, with its settings environment, and its stdout."""
    env = dict(os.environ)
    env["XDG_CONFIG_HOME"] = str(client.config_dir)
    completed = subprocess.run(
        [str(client.binary), "--root", str(client.root), *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        timeout=timeout,
        env=env,
    )
    if completed.returncode != 0:
        fail(f"`{' '.join(args)}` failed: {completed.stderr.strip()[-800:]}")
    return completed.stdout


def first_investigation(client: Client, package: str | None) -> Json:
    investigations = client.request("investigations")
    available = [i for i in investigations if i.get("available")]
    if package:
        available = [i for i in available if i["package"] == package]
    if not available:
        fail(f"no available investigation{f' of {package}' if package else ''}")
    return available[0]


def endpoint_call(client: Client, endpoint: Endpoint, method: str, params: Json) -> Json:
    """One call on a connection of its own, and its answer; an error answer is recorded with `client`'s."""
    endpoint.write(json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
    answer: Json = json.loads(endpoint.readline())
    client.record_error(answer)
    return answer


def check_names(client: Client) -> None:
    """On the endpoint, an agent names itself first: a call before `hello` is refused, a name in use is refused
    with the names connected and the connection closed, and a free name is taken."""
    assert client.discovered is not None
    other = Endpoint(client.discovered["endpoint"])
    try:
        answer = endpoint_call(client, other, "investigations", {})
        if answer.get("error", {}).get("code") != -32014:
            fail(f"a call before hello answered {answer}")
        if "result" not in endpoint_call(client, other, "describe", {}):
            fail("describe before hello was refused")
        answer = endpoint_call(client, other, "hello", {"name": AGENT_NAME.upper()})
        error = answer.get("error", {})
        if error.get("code") != -32013 or AGENT_NAME not in error.get("data", {}).get("connected", []):
            fail(f"a name in use answered {answer}")
        if other.readline() != b"":
            fail("the connection refused its name stayed open")
    finally:
        other.close()
    second = Endpoint(client.discovered["endpoint"])
    try:
        answer = endpoint_call(client, second, "hello", {"name": "rpc-check-second"})
        if answer.get("result", {}).get("connected") != [AGENT_NAME, "rpc-check-second"]:
            fail(f"a free name answered {answer}")
    finally:
        second.close()
    note("an agent names itself first: unnamed calls and a name in use are refused, a free name is taken")


def check_session(client: Client, out: Path, package: str | None, demos_wanted: list[str]) -> None:
    if client.transport in ("listen", "attach"):
        check_names(client)
    describe = client.request("describe")
    names = {method["name"] for method in describe["methods"]}
    for name in ("open", "step", "read"):
        if name not in names:
            fail(f"describe does not list {name}")
    investigation = first_investigation(client, package)
    demos = demos_wanted or list(investigation["demos"])
    if not demos:
        fail(f"{investigation['path']} has no demonstrations")
    for demo in demos:
        opened = client.request(
            "open",
            {"package": package_arg(investigation), "demo": demo},
        )
        if opened["demo"]["key"] != demo:
            fail(f"open returned demo {opened['demo']['key']}, not {demo}")
        read = client.request("read", {"target": "frame"})
        expected = snapshot(client, investigation, demo, out / demo)
        same(read_image(read), expected, f"{demo}: the whole frame")
        viewport = client.request("read", {"target": "viewport"})
        rect = viewport.get("rect")
        if rect is None:
            fail("read viewport did not say where it was")
        cropped = expected[rect["y"] : rect["y"] + rect["height"], rect["x"] : rect["x"] + rect["width"]]
        same(read_image(viewport), cropped, f"{demo}: the viewport")
        stepped = client.request("step", {"frames": 1})
        if stepped["frame"] <= opened["frame"]:
            fail("step did not draw a frame")
        note(f"{demo}: frame and viewport equal the snapshot, step drew a frame")
        check_instance(client, opened, demo)


def check_instance(client: Client, opened: Json, demo: str) -> None:
    """A call that names the demonstration instance `open` answered runs; one that names another is `moved-on`."""
    instance = opened.get("instance")
    if not isinstance(instance, int):
        fail(f"{demo}: open answered no instance: {opened}")
    client.request("step", {"frames": 1, "instance": instance})
    answer = client.call("read", {"target": "frame", "instance": instance + 1})
    error = answer.get("error") or {}
    if error.get("code") != -32012 or (error.get("data") or {}).get("kind") != "moved-on":
        fail(f"{demo}: a read of instance {instance + 1}, {instance} shown, answered {answer}")
    note(f"{demo}: a call naming its instance runs, one naming another is moved-on")


def open_first(client: Client, package: str | None) -> tuple[Json, Json]:
    investigation = first_investigation(client, package)
    demo = investigation["demos"][0]
    opened = client.request("open", {"package": package_arg(investigation), "demo": demo})
    return investigation, opened


def value_with_range(values: list[Json]) -> tuple[str, float]:
    """A scalar value with a declared range, and a distinct value inside it; not a camera channel, so the
    check exercises the dock's slider path rather than its camera action."""
    ordered = [entry for entry in values if not entry["key"].startswith(("camera.", "freeCamera."))]
    ordered += [entry for entry in values if entry["key"].startswith(("camera.", "freeCamera."))]
    for entry in ordered:
        if entry["type"] != "f32":
            continue
        ranges = entry.get("componentRanges") or ([entry["range"]] if entry.get("range") else [])
        if not ranges:
            continue
        low, high = ranges[0]
        default = (entry.get("default") or [low])[0]
        wanted = (low + high) / 2.0
        if abs(wanted - default) < 1e-6:
            wanted = low
        return entry["key"], wanted
    fail("the investigation has no ranged scalar value")


def check_values(client: Client, out: Path, package: str | None) -> None:
    investigation, _ = open_first(client, package)
    listed = client.request("values.list")
    from_cli = json.loads(run_cli(client, ["--package", package_arg(investigation), "values", "--json"]))
    if listed != from_cli:
        fail("values.list differs from `values --json`")
    note(f"{len(listed)} values equal `values --json`")
    key, wanted = value_with_range(listed)
    set_result = client.request("values.set", {"values": {key: wanted}})
    back = set_result["values"].get(key)
    if back is None or abs(back - wanted) > 1e-4:
        fail(f"values.set {key}={wanted} read back {back}")
    demo = investigation["demos"][0]
    client.request("step", {"frames": 16})
    read = client.request("read", {"target": "frame"})
    expected = snapshot(client, investigation, f"{demo}?{key}={wanted}", out / "values")
    same(read_image(read), expected, f"values.set {key}={wanted} equals the dock's still")
    note(f"{key}={wanted}: the RPC frame equals the snapshot with the dock's value")
    camera = client.request("camera.get")
    yaw = camera["main"]["yaw"]
    wanted_yaw = ((yaw + 10.0 + 180.0) % 360.0) - 180.0
    placed = client.request("camera.set", {"main": {"yaw": wanted_yaw}})
    if abs(placed["main"]["yaw"] - wanted_yaw) > 1e-3:
        fail(f"camera.set yaw left {placed['main']['yaw']}, not {wanted_yaw}")
    note("camera.set places the main camera")
    answer = client.call("camera.set", {"main": {"pitch": 100.0}})
    if answer.get("error", {}).get("code") != -32006:
        fail(f"camera pitch 100 answered {answer}, not -32006")
    note("an out-of-range camera field is -32006")
    answer = client.call("values.set", {"values": {"no.such.key": 1.0}})
    if answer.get("error", {}).get("code") != -32005:
        fail(f"an unknown value answered {answer}, not -32005")
    note("an unknown value is -32005")
    # A view stores its vectors by component: the whole vector reads them back, not the main view's.
    target = [1.0, 2.0, 3.0]
    view_set = client.request("values.set", {"values": {"view.main.freeCamera.target": target}})
    read_back = view_set["values"].get("view.main.freeCamera.target")
    if read_back != target:
        fail(f"a view's whole target read back {read_back}, not {target}")
    note("a view's whole vector reads back its own components")
    # The main view's camera target is a vector too: a scalar is refused before anything is stored.
    answer = client.call("values.set", {"values": {"view.main.camera.target": 1}})
    if answer.get("error", {}).get("code") != -32602:
        fail(f"a scalar camera target answered {answer}, not -32602")
    placed = client.request("values.set", {"values": {"view.main.camera.target": target}})
    if placed["values"].get("view.main.camera.target") != target:
        fail(
            f"a view's camera target read back {placed['values'].get('view.main.camera.target')}, not {target}"
        )
    note("a view's whole camera target resolves into components, and a scalar is refused")


def inspect_a_resource(client: Client, graph: Json) -> str:
    """Read an inspector image an edge names, trying targets until one has a picture in it; the image is
    checked stable by the caller's second read."""
    for edge in graph.get("edges", []):
        target = f"{edge['to']}.{edge['resource']}"
        try:
            first = client.request("read", {"target": target})
            second = client.request("read", {"target": target})
        except CheckError:
            continue
        a, b = read_image(first), read_image(second)
        if np.all(a == a[0, 0]):  # one colour throughout: no picture, try the next target
            continue
        same(a, b, f"{target}: two inspector reads")
        return target
    fail("no inspector image of the frame's edges has a picture")


def check_read_leaves_the_window(client: Client, target: str) -> bool:
    """An inspector read of `target` leaves the model and where the frame put its viewport as they were, and, on a
    demonstration whose frames do not build on the ones before, the next frame too: the read renders the main view
    once on its own, not through the window's frame. Whether the next frame was compared."""
    client.request("step", {"frames": 1})
    first = read_image(client.request("read", {"target": "viewport"}))
    client.request("step", {"frames": 1})
    state = (client.request("values.list"), client.request("camera.get"))
    placed = client.request("read", {"target": "viewport"})
    second = read_image(placed)
    client.request("read", {"target": target})
    after = client.request("read", {"target": "viewport"})
    if (client.request("values.list"), client.request("camera.get")) != state:
        fail(f"{target}: an inspector read changed the values or the cameras")
    if after.get("rect") != placed.get("rect"):
        fail(f"{target}: an inspector read moved the viewport")
    note(f"{target}: an inspector read leaves the values, the cameras, and the viewport's place as they were")
    if first.shape != second.shape or np.any(first != second):
        # Frames that build on the ones before (accumulation, temporal reuse) take the read's render as one of theirs.
        print(f"    {target}: consecutive viewport frames differ")
        return False
    if client.transport != "attach":
        # The live viewport read waits for a new frame. A session returns the last one until stepped.
        client.request("step", {"frames": 1})
        after = client.request("read", {"target": "viewport"})
    same(read_image(after), second, f"{target}: the frame after a read")
    note(f"{target}: the frame after an inspector read is the one without it")
    return True


def check_read_on_still_frames(client: Client, skip: str) -> bool:
    """The next frame after an inspector read compared on the first investigation (other than `skip`) whose
    frames do not build on each other."""
    for investigation in [i for i in client.request("investigations") if i.get("available")]:
        if investigation["package"] == skip:
            continue
        if not investigation["demos"]:
            continue
        client.request("open", {"package": package_arg(investigation), "demo": investigation["demos"][0]})
        try:
            target = inspect_a_resource(client, client.request("graph"))
        except CheckError:
            continue
        if check_read_leaves_the_window(client, target):
            return True
    return False


def check_inspector_viewport(client: Client, target: str, investigation: Json, package: str | None) -> None:
    """Compare a stable viewport across inspection, staying within any requested package."""
    if check_read_leaves_the_window(client, target):
        return
    if package is None:
        compared = check_read_on_still_frames(client, investigation["package"])
        client.request("open", {"package": package_arg(investigation), "demo": investigation["demos"][0]})
        if compared:
            return
    client.skipped += 1
    scope = package or "the available investigations"
    print(f"SKIP  no stable viewport in {scope} to compare after an inspector read")


def check_inspect(client: Client, out: Path, package: str | None) -> None:
    investigation, _ = open_first(client, package)
    graph = client.request("graph")
    from_cli = json.loads(
        run_cli(client, ["--package", package_arg(investigation), "graph", "--json"])
    )
    if graph != from_cli:
        fail("graph differs from `graph --json`")
    note(f"{len(graph['nodes'])} graph nodes equal `graph --json`")
    client.request("step", {"frames": 60})
    perf = client.request("perf")
    if perf["timestamps"]:
        if not perf["passes"]:
            fail("perf has timestamps but no passes")
        for pass_ in perf["passes"]:
            if pass_["meanMs"] < 0 or pass_["p95Ms"] < 0:
                fail(f"perf pass {pass_['name']} has a negative time")
        note(f"perf reports {len(perf['passes'])} passes")
    else:
        if perf["passes"]:
            fail("perf has passes without timestamps")
        note("perf reports no timestamp queries on this GPU")
    before = read_image(client.request("read", {"target": "frame"}))
    target = inspect_a_resource(client, graph)
    after = read_image(client.request("read", {"target": "frame"}))
    same(after, before, "the frame after an inspector read")
    note(f"{target}: the inspector image is stable and the frame is unchanged")
    check_inspector_viewport(client, target, investigation, package)
    small = client.request("read", {"target": "viewport", "maxSide": 100})
    if max(small["width"], small["height"]) > 100:
        fail(f"maxSide left a {small['width']}x{small['height']} image")
    rect = small.get("rect")
    if rect is not None and (
        rect["x"] + rect["width"] > rect["frame"][0]
        or rect["y"] + rect["height"] > rect["frame"][1]
    ):
        fail(f"maxSide rect {rect} leaves its source frame")
    note("maxSide downscales and its rect stays in the source frame")
    raw = client.request("read", {"target": "frame", "format": "raw", "maxSide": 64})
    if len(base64.b64decode(raw["data"])) != raw["width"] * raw["height"] * 4:
        fail("raw read is not width x height RGBA")
    note("a raw read is RGBA bytes")
    answer = client.call("read", {"target": "no-such-node.hdr"})
    error = answer.get("error", {})
    if error.get("code") != -32602 or error.get("data", {}).get("kind") != "unknown-node":
        fail(f"an unknown node answered {answer}, not -32602 unknown-node")
    if not error["data"].get("known"):
        fail("an unknown node's error does not name the known nodes")
    note("an unknown node is -32602 with the known nodes")


def git_clean() -> bool:
    completed = subprocess.run(
        ["git", "-C", str(ROOT), "status", "--porcelain"],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return completed.returncode == 0 and not completed.stdout.strip()


@contextlib.contextmanager
def swapped(path: Path, text: str) -> Iterator[None]:
    """Writes `text` over a tracked file for the body's duration, restoring its bytes exactly."""
    original = path.read_bytes()
    try:
        path.write_text(text, encoding="utf-8")
        yield
    finally:
        path.write_bytes(original)


def resource_files(client: Client) -> list[Json]:
    return json.loads(run_cli(client, ["resources", "--json"]))


def resource_path(resources: list[Json], wanted: str) -> Path:
    for resource in resources:
        if resource["id"] == wanted:
            return ROOT / resource["source"]
    fail(f"no resource `{wanted}`")


def first_matching(resources: list[Json], predicate: Callable[[Json], bool]) -> Json:
    for resource in resources:
        if predicate(resource):
            return resource
    fail("no matching resource")


def reload_ok(client: Client) -> Json:
    """A reload that reports no content error."""
    result = client.request("reload")
    if result["errors"]:
        fail(f"reload reported {result['errors']}")
    return result


def text_edit(client: Client) -> tuple[Path, str]:
    """The lab's English table with a visible status key changed, and the file to restore."""
    english = first_matching(resource_files(client), lambda r: r["id"] == "render_lab.text/en")
    path = ROOT / english["source"]
    source = path.read_text(encoding="utf-8")
    changed = re.sub(r"(?m)^viewer-paused = .*$", "viewer-paused = paused for the reload check", source)
    if changed == source:
        fail("no viewer-paused key in the lab's English text")
    return path, changed


def check_shader_reload(
    client: Client, investigation: Json, opened: Json, original: np.ndarray
) -> None:
    package_name = investigation["package"]
    shader = first_matching(
        resource_files(client),
        lambda r: r["id"].startswith(f"{package_name}.")
        and r["source"].endswith(".wgsl")
        and not r["built"],
    )
    with swapped(ROOT / shader["source"], "this is not wgsl\n"):
        result = client.request("reload")
        if not result["errors"]:
            fail("a broken shader reloaded without an error")
        if result["reopened"]:
            fail("a broken shader reopened the session")
        same(read_image(client.request("read", {"target": "frame"})), original, "a broken shader kept the frame")
        client.request("step", {"frames": 1})
        # The broken shader was rolled back: opening the demonstration again still works.
        client.request(
            "open",
            {"package": package_arg(investigation), "demo": opened["demo"]["key"]},
        )
        same(read_image(client.request("read", {"target": "frame"})), original, "a broken shader rolled back")
        note(f"shader {shader['id']}: a broken edit is reported and rolled back")
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), original, "the restored shader")
    note("the restored shader draws the same frame")


def check_package_text_reload(
    client: Client, investigation: Json, opened: Json, original: np.ndarray
) -> None:
    package = investigation["package"]
    resource = first_matching(
        resource_files(client), lambda r: r["id"] == f"{package}.text/en"
    )
    path = ROOT / resource["source"]
    source = path.read_text(encoding="utf-8")
    title = opened["demo"]["title"]
    changed, count = re.subn(
        r'(?m)^([A-Za-z0-9_-]+) = "?' + re.escape(title) + r'"?$',
        r'\1 = Reloaded demo title',
        source,
    )
    if count == 0:
        fail(f"no text key of `{package}` holds the demonstration title `{title}`")
    broken = re.sub(
        r'(?m)^([A-Za-z0-9_-]+) = "?' + re.escape(title) + r'"?$',
        r'\1 = {',
        source,
    )
    with swapped(path, broken):
        result = client.request("reload")
        if not result["errors"]:
            fail("broken package text reloaded without an error")
        if result["reopened"]:
            fail("broken package text reopened the session")
        again = client.request(
            "open",
            {"package": package_arg(investigation), "demo": opened["demo"]["key"]},
        )
        if again["demo"]["title"] != title:
            fail("broken package text went live instead of the old table")
        note(f"{package}: broken text is reported and not committed")
    reload_ok(client)
    with swapped(path, changed):
        reload_ok(client)
        again = client.request(
            "open",
            {"package": package_arg(investigation), "demo": opened["demo"]["key"]},
        )
        if again["demo"]["title"] != "Reloaded demo title":
            fail("a package's own text table did not reload")
        note(f"{package}: the package's own text table reloads")
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), original, "the restored package text")


def check_text_reload(client: Client, original: np.ndarray) -> None:
    path, changed = text_edit(client)
    with swapped(path, changed):
        result = client.request("reload")
        if result["errors"]:
            fail(f"a text edit did not reload: {result['errors']}")
        if not result["reopened"]:
            fail("a text edit did not reopen the session")
        if np.array_equal(read_image(client.request("read", {"target": "frame"})), original):
            fail("a text edit left the frame unchanged")
        note("a text edit reloads and changes the frame")
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), original, "the restored text")
    note("the restored text draws the same frame")


def check_scene_reload(client: Client, opened: Json, original: np.ndarray) -> None:
    scene_id = opened["scene"]
    if "." not in scene_id:
        scene_id = f"render_lab.scene/{scene_id}"
    scene = resource_path(resource_files(client), scene_id)
    # A valid edit is the same scene with a blank line added: a `.lam` source must be converted the way the lab
    # reads it before it is checked, or a valid edit would be mistaken for a broken one.
    with swapped(scene, scene.read_text(encoding="utf-8") + "\n"):
        result = client.request("reload")
        if result["errors"]:
            fail(f"a valid scene edit did not reload: {result['errors']}")
        if not result["reopened"]:
            fail("a valid scene edit did not reopen the session")
        same(read_image(client.request("read", {"target": "frame"})), original, "a valid scene edit")
        note(f"scene {scene_id}: a valid edit reloads")
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), original, "the restored valid scene")
    with swapped(scene, "this is not a scene\n"):
        result = client.request("reload")
        if not result["errors"]:
            fail("a broken scene reloaded without an error")
        same(read_image(client.request("read", {"target": "frame"})), original, "a broken scene kept the frame")
        client.request("step", {"frames": 1})
        note(f"scene {scene_id}: a broken edit is reported and the frame kept")
    # A rejected scene is not committed, so restoring it is no edit: the frame is the one the step left.
    after = read_image(client.request("read", {"target": "frame"}))
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), after, "the restored scene")
    note("the restored scene leaves the frame as it was")


def check_script_reload(client: Client, package_name: str, original: np.ndarray) -> None:
    script = next(
        (
            resource
            for resource in resource_files(client)
            if resource["id"].startswith(f"{package_name}.") and ".script/" in resource["id"]
        ),
        None,
    )
    if script is None:
        note("no script for this package; script reload not checked")
        return
    before = read_image(client.request("read", {"target": "frame"}))
    with swapped(ROOT / script["source"], "this is not lamlet\n"):
        result = client.request("reload")
        if not result["errors"]:
            fail("a broken script reloaded without an error")
        same(read_image(client.request("read", {"target": "frame"})), before, "a broken script kept the frame")
        client.request("step", {"frames": 1})
        note(f"script {script['id']}: a broken edit is reported and the frame kept")
    # A rolled-back script is not committed, so restoring it is no edit: the frame is the one the step left.
    after = read_image(client.request("read", {"target": "frame"}))
    reload_ok(client)
    same(read_image(client.request("read", {"target": "frame"})), after, "the restored script")
    note("the restored script leaves the frame as it was")


def check_camera_reload(client: Client) -> None:
    """A reload that reopens keeps the camera the session set."""
    before = client.request("camera.get")["main"]["yaw"]
    wanted = ((before + 7.0 + 180.0) % 360.0) - 180.0
    client.request("camera.set", {"main": {"yaw": wanted}})
    path, changed = text_edit(client)
    with swapped(path, changed):
        reload_ok(client)
        if abs(client.request("camera.get")["main"]["yaw"] - wanted) > 1e-3:
            fail("a reload did not keep the camera")
    reload_ok(client)
    if abs(client.request("camera.get")["main"]["yaw"] - wanted) > 1e-3:
        fail("the second reload did not keep the camera")
    client.request("camera.set", {"main": {"yaw": before}})
    note("the camera survives reloads that reopen")


def check_reload(client: Client, out: Path, package: str | None, allow_dirty: bool) -> None:
    if not allow_dirty and not git_clean():
        fail("the reload phase edits tracked files; commit or stash the working tree first")
    investigation, opened = open_first(client, package)
    original = read_image(client.request("read", {"target": "frame"}))
    check_shader_reload(client, investigation, opened, original)
    check_text_reload(client, original)
    check_package_text_reload(client, investigation, opened, original)
    check_scene_reload(client, opened, original)
    check_script_reload(client, investigation["package"], original)
    empty = client.request("reload")
    if empty["errors"]:
        fail(f"a reload with no edits reported {empty['errors']}")
    if empty["reopened"]:
        fail("a reload with no edits reopened the session")
    note("a reload with no edits is clean and does not reopen")
    check_camera_reload(client)
    if not allow_dirty and not git_clean():
        fail("the reload phase left the working tree dirty")


def write_experiment(path: Path, investigation: Json, demo: str, frames: int, repeats: int = 1) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        "\n".join(
            [
                'name = "rpc-check"',
                'description = "the RPC job check"',
                f'investigation = "{investigation["path"]}"',
                f'demo = "{demo}"',
                "resolution = [320, 180]",
                f"frames = {frames}",
                "warmup = 0",
                f"repeats = {repeats}",
                'metrics = ["cpu_ms"]',
                "",
            ]
        ),
        encoding="utf-8",
    )


def wait_job(client: Client, job_id: int, timeout: float = 900.0) -> Json:
    deadline = time.time() + timeout
    while time.time() < deadline:
        status = client.request("job.status", {"id": job_id})
        if status["state"] != "running":
            return status
        time.sleep(0.1)
    fail(f"job {job_id} did not finish within {timeout:.0f} s")


def progress_lines(client: Client, job_id: int) -> int:
    return sum(
        1
        for note in client.notifications
        if note.get("method") == "job.progress" and note.get("params", {}).get("job") == job_id
    )


def long_experiment(client: Client, investigation: Json, demo: str, out: Path) -> int:
    """Starts an experiment big enough to still be running, and returns its job id."""
    for frames in (400, 1600):
        big = out / "experiments" / f"big-{frames}.toml"
        write_experiment(big, investigation, demo, frames=frames)
        job = client.request("experiment", {"file": str(big)})["job"]
        deadline = time.time() + 30
        while time.time() < deadline:
            if client.request("job.status", {"id": job})["state"] == "running":
                return job
            time.sleep(0.05)
    fail("no experiment stayed running long enough to cancel")


def check_jobs(client: Client, out: Path, package: str | None) -> None:
    investigation, opened = open_first(client, package)
    demo = opened["demo"]["key"]
    small = out / "experiments" / "small.toml"
    write_experiment(small, investigation, demo, frames=1)
    job_id = client.request("experiment", {"file": str(small)})["job"]
    status = wait_job(client, job_id)
    if status["state"] != "passed":
        fail(f"a small experiment did not pass: {status}")
    result = status.get("result") or {}
    runs = (result.get("results") or {}).get("runs") or []
    if len(runs) != 1 or runs[0].get("name") != "base":
        fail(f"the experiment's results are not one base run: {runs}")
    manifest = result.get("manifest") or {}
    if manifest.get("investigation") not in (investigation["path"], None):
        fail(f"the experiment's manifest names {manifest.get('investigation')}")
    cli_out = out / "experiments" / "cli"
    run_cli(
        client,
        ["--package", package_arg(investigation), "experiment", str(small), "--out", str(cli_out)],
        timeout=900,
    )
    cli_results = json.loads((cli_out / "results.json").read_text(encoding="utf-8"))
    if len(cli_results["runs"]) != len(runs) or cli_results["metrics"] != result["results"]["metrics"]:
        fail("the job's results differ from the CLI's run of the same file")
    note(f"experiment job {job_id}: passed, {progress_lines(client, job_id)} progress lines, results match the CLI")
    answer = client.call("job.status", {"id": 999999})
    if answer.get("error", {}).get("code") != -32008:
        fail(f"an unknown job answered {answer}, not -32008")
    note("an unknown job is -32008")
    running = long_experiment(client, investigation, demo, out)
    answer = client.call("step", {"frames": 1})
    if answer.get("error", {}).get("code") != -32007:
        fail(f"step during a job answered {answer}, not -32007")
    note("drawing during a job is -32007")
    cancelled = client.request("job.cancel", {"id": running})
    if not cancelled.get("cancelled"):
        fail(f"cancelling the long experiment answered {cancelled}")
    status = client.request("job.status", {"id": running})
    if status["state"] == "running":
        if not status.get("cancelling"):
            fail("a cancelled job is not marked cancelling while it is still busy")
        answer = client.call("step", {"frames": 1})
        if answer.get("error", {}).get("code") != -32007:
            after = client.request("job.status", {"id": running})
            if after["state"] == "running":
                fail("the session drew while a cancelled job still ran")
    status = wait_job(client, running)
    if status["state"] != "cancelled":
        fail(f"the cancelled experiment ended {status['state']}")
    client.request("step", {"frames": 1})
    note("a cancelled job lets the session draw again")
    job = client.request("selftest", {"package": "no-such-package"})["job"]
    status = wait_job(client, job)
    if status["state"] != "failed":
        fail(f"a self-test of an unknown package ended {status['state']}")
    first = status["durationMs"]
    time.sleep(0.3)
    later = client.request("job.status", {"id": job})["durationMs"]
    if later != first:
        fail(f"a finished job's duration kept growing ({first} → {later})")
    note("a self-test job that fails is reported, its duration fixed")


def check_errors(client: Client, package: str | None) -> None:
    answer = client.call("open", {"package": "no-such-package"})
    error = answer.get("error", {})
    if error.get("code") != -32001:
        fail(f"an unknown package answered {error}, not -32001")
    note("an unknown package is -32001")
    investigation = first_investigation(client, package)
    answer = client.call(
        "open", {"package": package_arg(investigation), "demo": "no-such-demo"}
    )
    error = answer.get("error", {})
    if error.get("code") != -32003:
        fail(f"an unknown demo answered {error}, not -32003")
    note("an unknown demo is -32003")


def check_images(client: Client, investigation: Json) -> None:
    """`images.list`, and a read of each kind it lists that is not the frame's."""
    targets = client.request("images.list")["targets"]
    kinds = {target["kind"] for target in targets}
    for kind in ("frame", "view", "resource", "inspect"):
        if kind not in kinds:
            fail(f"images.list has no {kind} target: {sorted(kinds)}")
    resource = next(t["target"] for t in targets if t["kind"] == "resource")
    image = read_image(client.request("read", {"target": resource}))
    if image.shape[0] < 1 or image.shape[1] < 1:
        fail(f"{resource} read nothing")
    note(f"images.list lists {len(targets)} targets; {resource} reads {image.shape[1]}x{image.shape[0]}")
    for target in [t["target"] for t in targets if t["kind"] == "image"][:3]:
        image = read_image(client.request("read", {"target": target}))
        note(f"{target} reads {image.shape[1]}x{image.shape[0]}")
    answer = client.call("read", {"target": "image:no-such-image"})
    if answer.get("error", {}).get("data", {}).get("kind") != "unknown-image":
        fail(f"an unknown image answered {answer}")
    note("an unknown image is refused with the known ones")


def check_demo(client: Client, out: Path, package: str | None) -> None:
    """The demonstration methods on the headless session: images, a caption in the frame, animations, waits, the
    panel opened, and a timeline refused where there is none."""
    investigation = first_investigation(client, package)
    client.request("open", {"package": package_arg(investigation), "demo": investigation["demos"][0]})
    check_images(client, investigation)
    client.request("step", {"frames": 2})
    before = read_image(client.request("read", {"target": "frame"}))
    shown = client.request("caption.show", {"text": "An agent's caption"})
    client.request("step", {"frames": 1})
    captioned = read_image(client.request("read", {"target": "frame"}))
    Image.fromarray(captioned).save(out / "caption.png")
    # The frame moves on between the two reads; the caption's own change is the bottom quarter's.
    bottom = before.shape[0] * 3 // 4
    if not np.any(before[bottom:] != captioned[bottom:]):
        fail("the caption drew nothing at the bottom of the frame")
    if not client.request("caption.clear", {"id": shown["id"]})["cleared"]:
        fail("caption.clear did not clear the caption")
    note("caption.show draws its line at the bottom of the frame, caption.clear takes it away")
    camera = client.request("camera.get")["main"]
    yaw = (camera["yaw"] + 30.0 + 180.0) % 360.0 - 180.0
    client.request("camera.animate", {"main": {"yaw": yaw}, "seconds": 0.3, "wait": True})
    client.request("step", {"frames": 1})
    after = client.request("camera.get")["main"]["yaw"]
    if abs((after - yaw + 180.0) % 360.0 - 180.0) > 0.01:
        fail(f"camera.animate ended at yaw {after}, not {yaw}")
    note("camera.animate with wait answers when the camera is where it asked")
    animation = client.request("camera.animate", {"main": {"yaw": camera["yaw"]}, "seconds": 60})
    if not client.request("animate.cancel", {"id": animation["id"]})["cancelled"]:
        fail("animate.cancel did not find the running animation")
    note("animate.cancel stops a running animation")
    waited = client.request("wait", {"seconds": 0.1})
    if waited.get("waited") != {"seconds": 0.1}:
        fail(f"wait answered {waited}")
    # A headless session draws only on `step`: a wait for frames would never end, and is refused.
    answer = client.call("wait", {"frames": 1})
    if answer.get("error", {}).get("code") != -32012:
        fail(f"a headless wait for frames answered {answer}")
    opened = client.request("ui.open", {"panel": "graph"})
    if opened["panel"] != "graph":
        fail(f"ui.open answered {opened}")
    answer = client.call("ui.open", {"tab": "no-such-tab"})
    if answer.get("error", {}).get("data", {}).get("kind") != "unknown-tab":
        fail(f"an unknown tab answered {answer}")
    answer = client.call("ui.open", {"panel": "no-such-panel"})
    if answer.get("error", {}).get("data", {}).get("kind") != "unknown-panel":
        fail(f"an unknown panel answered {answer}")
    answer = client.call("timeline.play", {})
    if answer.get("error", {}).get("code") != -32012:
        fail(f"timeline.play without a timeline answered {answer}")
    note("wait, ui.open (and its unknown tab and panel), and timeline.play without a timeline answer as they should")


def check_attach(client: Client, package: str | None) -> None:
    """The desktop lab's window, driven through its remote endpoint: the live host opens, waits for frames, reads
    what the window drew, and refuses what would start a second GPU process."""
    check_names(client)
    described = client.request("describe")
    if described.get("host") != "live":
        fail(f"describe names the host {described.get('host')}, not live")
    note("describe names the live host")
    investigation = first_investigation(client, package)
    demos = list(investigation["demos"])
    if not demos:
        fail(f"{investigation['path']} has no demonstrations")
    for demo in [demos[-1], demos[0]]:
        opened = client.request("open", {"package": package_arg(investigation), "demo": demo})
        if opened["demo"]["key"] != demo or len(opened.get("window", [])) != 2:
            fail(f"open answered {opened}")
        width, height = opened["window"]
        frame = read_image(client.request("read", {"target": "frame"}))
        if frame.shape[:2] != (height, width):
            fail(f"{demo}: read a {frame.shape[1]}x{frame.shape[0]} frame of a {width}x{height} window")
        viewport = client.request("read", {"target": "viewport"})
        if viewport.get("rect") is None:
            fail(f"{demo}: read viewport did not say where it was")
        stepped = client.request("step", {"frames": 3})
        if stepped["frame"] < opened["frame"] + 3:
            fail(f"{demo}: step answered at frame {stepped['frame']}, opened at {opened['frame']}")
        waited = client.request("wait", {"frames": 2})
        if waited["frame"] < stepped["frame"] + 2 or waited.get("waited") != {"frames": 2}:
            fail(f"{demo}: wait for 2 frames answered {waited} after frame {stepped['frame']}")
        note(f"{demo}: opened in the window, its frame and viewport read, step and wait waited for its frames")
        check_instance(client, opened, demo)
        client.request("wait", {"frames": 1, "instance": opened["instance"]})
        note(f"{demo}: a wait for frames takes its instance")
    target = inspect_a_resource(client, client.request("graph"))
    check_inspector_viewport(client, target, investigation, package)
    answer = client.call("experiment", {"file": "none.toml"})
    if answer.get("error", {}).get("code") != -32012:
        fail(f"experiment on the window answered {answer}, not -32012")
    note("experiment on the window is -32012 (unavailable)")


def check_before_open(client: Client) -> None:
    answer = client.call("read", {"target": "frame"})
    error = answer.get("error", {})
    if error.get("code") != -32000:
        fail(f"read before open answered {error}, not -32000")
    note("read before open is -32000")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--out", type=Path, default=None)
    parser.add_argument("--package", help="the investigation's package (default: the first available)")
    parser.add_argument("--demo", action="append", default=[], help="a demonstration to check (repeatable)")
    parser.add_argument(
        "--phase", action="append", default=[], choices=["session", "values", "inspect", "reload", "jobs", "demo"]
    )
    parser.add_argument("--all", action="store_true", help="run every phase in order")
    parser.add_argument(
        "--transport",
        choices=TRANSPORTS,
        default="stdio",
        help="speak on stdin/stdout, or start `rpc --listen` and speak on the endpoint its discovery file names",
    )
    parser.add_argument(
        "--attach",
        action="store_true",
        help="start the desktop lab (`home --remote on`, a window: needs a display) and check it on its endpoint",
    )
    parser.add_argument(
        "--headless",
        action="store_true",
        help="with --attach: the desktop lab without a window (`home --window headless`; no display needed)",
    )
    parser.add_argument("--keep", action="store_true")
    parser.add_argument(
        "--allow-dirty",
        action="store_true",
        help="run the reload phase with a dirty tree (it still restores every file it edits)",
    )
    options = parser.parse_args()
    if not options.binary.is_file():
        print(
            f"no {options.binary}; build it with `cargo build --release --locked --offline`",
            file=sys.stderr,
        )
        return 2
    phases = options.phase or (
        ["session", "values", "inspect", "reload", "jobs", "demo"] if options.all else ["session"]
    )
    if options.attach:
        phases, options.transport = ["attach"], "attach"
    if options.out is None:
        # Without `--out`, a fresh folder of this user's own, removed afterwards.
        options.out = Path(tempfile.mkdtemp(prefix="rpc-check-"))
        made_out = True
    else:
        made_out = not options.out.exists()
        options.out.mkdir(parents=True, exist_ok=True)
    # The run writes into a folder of its own inside `--out`, and removes only that (and `--out`, if it made it).
    work = Path(tempfile.mkdtemp(prefix="run-", dir=options.out))
    skipped = 0
    try:
        for phase in phases:
            # Each phase has a session of its own, so one phase's open viewer cannot change the next one's checks.
            try:
                client = Client(options.binary, ROOT, transport=options.transport, headless=options.headless)
            except CheckError as error:
                print(f"FAIL {error}", file=sys.stderr)
                return 1
            try:
                run_phase(client, phase, work, options)
                client.check_errors_described()
                skipped += client.skipped
            except CheckError as error:
                print(f"FAIL {error}", file=sys.stderr)
                print(f"stderr: {client.tail()}", file=sys.stderr)
                return 1
            finally:
                client.close()
    finally:
        if options.keep:
            print(f"outputs kept in {work}")
        else:
            shutil.rmtree(work, ignore_errors=True)
            if made_out:
                with contextlib.suppress(OSError):
                    options.out.rmdir()
    print(f"rpc check finished with {skipped} skipped" if skipped else "rpc check passed")
    return 0


def run_phase(client: Client, phase: str, out: Path, options: argparse.Namespace) -> None:
    """One phase's checks on its own session."""
    if phase == "values":
        check_values(client, out, options.package)
    elif phase == "inspect":
        check_inspect(client, out, options.package)
    elif phase == "reload":
        check_reload(client, out, options.package, options.allow_dirty)
    elif phase == "jobs":
        check_jobs(client, out, options.package)
    elif phase == "demo":
        check_demo(client, out, options.package)
    elif phase == "attach":
        check_attach(client, options.package)
    elif phase == "session":
        check_before_open(client)
        check_session(client, out, options.package, options.demo)
        check_errors(client, options.package)
    else:
        fail(f"the {phase} phase is not written yet")


if __name__ == "__main__":
    raise SystemExit(main())
