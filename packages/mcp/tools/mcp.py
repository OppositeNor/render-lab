"""A stdio MCP server for one private Render Lab RPC session."""

import base64
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from typing import Any

Object = dict[str, Any]
# 2025-03-26 requires receiving JSON-RPC batches; this loop handles single messages.
VERSIONS = ("2025-11-25", "2025-06-18", "2024-11-05")
METHODS = {"session_" + key.replace(".", "_"): key for key in (
    "investigations", "packages", "open", "step", "read", "images.list",
    "values.list", "values.set", "camera.get", "camera.set", "graph", "perf",
)}
STANDALONE_NAMES = ("frame_graph", "inspect", "dag", "graph_resources", "pass_source", "performance")
CLI_TIMEOUT = 300.0
PACKAGE_SCHEMA = {
    "type": "string",
    "description": "the package, or `<package>:<engine>/<feature>`",
}
NODE_SCHEMA = {
    "type": "string",
    "description": "a node of the frame graph (`frame_graph` lists them)",
}
INSPECT_PARAMS_SCHEMA = {
    "description": "inspector parameters: an object mapping names to a number or a nonempty list of numbers, "
    "or a `name=value&...` query string",
    "oneOf": [
        {
            "type": "object",
            "additionalProperties": {
                "oneOf": [
                    {"type": "number"},
                    {"type": "array", "items": {"type": "number"}, "minItems": 1},
                ]
            },
        },
        {"type": "string"},
    ],
}


def encode(value: object) -> str:
    return json.dumps(value, allow_nan=False, separators=(",", ":"))


def tail(text: str, limit: int = 4000) -> str:
    return text if len(text) <= limit else text[-limit:]


class ToolFailure(RuntimeError):
    """A tool call that could not produce a report or image, as MCP tool error content."""

    def __init__(self, kind: str, message: str, **details: object) -> None:
        super().__init__(message)
        self.kind = kind
        self.message = message
        self.details = details

    def payload(self) -> Object:
        return {"error": {"kind": self.kind, "message": self.message, **self.details}}


class Rpc:
    def __init__(self) -> None:
        self.process = subprocess.Popen(
            [os.environ["RENDER_LAB_BIN"], "rpc"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
        )
        self.sequence = 0

    def request(self, method: str, params: Object) -> Object:
        self.sequence += 1
        message = {"jsonrpc": "2.0", "id": self.sequence, "method": method, "params": params}
        assert self.process.stdin and self.process.stdout
        print(encode(message), file=self.process.stdin, flush=True)
        for line in self.process.stdout:
            reply = json.loads(line)
            if "id" not in reply:
                continue
            if reply["id"] != self.sequence:
                raise RuntimeError("Unexpected Render Lab RPC response ID")
            return reply
        raise RuntimeError("Render Lab RPC stopped. Restart the MCP server.")

    def close(self) -> None:
        try:
            self.process.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.communicate()


def as_text(value: str | bytes | None) -> str:
    if value is None:
        return ""
    if isinstance(value, bytes):
        return value.decode("utf-8", errors="replace")
    return value


class Cli:
    """Runs the installed binary once per standalone tool call, without touching the RPC session."""

    def __init__(self, output_dir: str | None = None) -> None:
        self.binary = os.environ["RENDER_LAB_BIN"]
        self.timeout = float(os.environ.get("RENDER_LAB_MCP_TIMEOUT", str(CLI_TIMEOUT)))
        self._temp = None if output_dir is not None else tempfile.TemporaryDirectory(prefix="render-lab-mcp-")
        self.output_dir = output_dir if output_dir is not None else self._temp.name

    def close(self) -> None:
        if self._temp is not None:
            self._temp.cleanup()
            self._temp = None

    def command(self, args: list[str], package: str | None) -> list[str]:
        return [self.binary] + (["--package", package] if package else []) + args

    def run(
        self, args: list[str], package: str | None = None, timeout: float | None = None
    ) -> subprocess.CompletedProcess[str]:
        command = self.command(args, package)
        try:
            return subprocess.run(
                command,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=self.timeout if timeout is None else timeout,
            )
        except subprocess.TimeoutExpired as exc:
            stderr = as_text(exc.stderr)
            raise ToolFailure(
                "timeout",
                f"`{' '.join(command)}` timed out after {self.timeout if timeout is None else timeout:.0f} s",
                command=command,
                status=None,
                stdout=tail(as_text(exc.stdout)),
                stderr=tail(stderr),
            ) from exc
        except OSError as exc:
            raise ToolFailure(
                "launch",
                f"could not launch `{' '.join(command)}`: {exc}",
                command=command,
                status=None,
                stdout="",
                stderr=str(exc),
            ) from exc
    def failed(
        self, args: list[str], package: str | None, completed: subprocess.CompletedProcess[str]
    ) -> ToolFailure:
        command = self.command(args, package)
        stderr = tail(completed.stderr.strip())
        last = next((line.strip() for line in reversed(stderr.splitlines()) if line.strip()), "")
        message = f"`{' '.join(command)}` exited with status {completed.returncode}"
        if last:
            message += f": {last}"
        return ToolFailure(
            "cli-exit",
            message,
            command=command,
            status=completed.returncode,
            stdout=tail(completed.stdout.strip()),
            stderr=stderr,
        )

    def json(
        self, args: list[str], package: str | None = None, allow_error_json: bool = False
    ) -> Any:
        completed = self.run(args, package)
        value: Any = None
        if completed.stdout.strip():
            try:
                value = json.loads(completed.stdout)
            except (json.JSONDecodeError, RecursionError):
                value = None
        if completed.returncode != 0:
            if allow_error_json and value is not None:
                return value
            raise self.failed(args, package, completed)
        if value is None:
            command = self.command(args, package)
            raise ToolFailure(
                "output",
                f"`{' '.join(command)}` did not print JSON",
                command=command,
                status=completed.returncode,
                stdout=tail(completed.stdout.strip()),
                stderr=tail(completed.stderr.strip()),
            )
        return value

    def text(self, args: list[str], package: str | None = None) -> str:
        completed = self.run(args, package)
        if completed.returncode != 0:
            raise self.failed(args, package, completed)
        return completed.stdout

    def snapshot(self, package: str, page: str, name: str) -> tuple[Object, bytes]:
        directory = tempfile.mkdtemp(dir=self.output_dir)
        png = os.path.join(directory, f"{name}.png")
        args = ["home", "--snapshot", png, "--page", page]
        try:
            completed = self.run(args, package)
            if completed.returncode != 0:
                raise self.failed(args, package, completed)
            try:
                with open(png, "rb") as file:
                    data = file.read()
            except OSError as exc:
                raise ToolFailure(
                    "output",
                    f"the snapshot did not write `{png}`: {exc}",
                    page=page,
                    path=png,
                    status=completed.returncode,
                    stdout=tail(completed.stdout.strip()),
                    stderr=tail(completed.stderr.strip()),
                ) from exc
            width, height = png_size(data, png)
        except Exception:
            # A failed call must not leave its per-call directory behind.
            shutil.rmtree(directory, ignore_errors=True)
            raise
        return {"page": page, "width": width, "height": height, "path": png}, data


def png_size(data: bytes, path: str) -> tuple[int, int]:
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        raise ToolFailure("output", f"`{path}` is not a PNG")
    width, height = struct.unpack(">II", data[16:24])
    return int(width), int(height)


def png_content(metadata: Object, data: bytes) -> Object:
    return {
        "content": [
            {"type": "text", "text": encode(metadata)},
            {"type": "image", "mimeType": "image/png", "data": base64.b64encode(data).decode("ascii")},
        ],
        "isError": False,
    }


def check_args(args: Object, allowed: tuple[str, ...]) -> None:
    unknown = sorted(set(args) - set(allowed))
    if unknown:
        raise ToolFailure("arguments", f"unknown argument(s): {', '.join(unknown)}")


def string_arg(args: Object, key: str) -> str:
    value = args.get(key)
    if not isinstance(value, str) or not value:
        raise ToolFailure("arguments", f"`{key}` must be a non-empty string")
    return value


def optional_string(args: Object, key: str) -> str | None:
    value = args.get(key)
    if value is None:
        return None
    if not isinstance(value, str) or not value:
        raise ToolFailure("arguments", f"`{key}` must be a non-empty string")
    return value


def parameter_number(value: object) -> str | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    if isinstance(value, float) and not math.isfinite(value):
        return None
    return str(value) if isinstance(value, int) else repr(value)


def format_params(params: object) -> str:
    if params is None:
        return ""
    if isinstance(params, str):
        return params.removeprefix("?")
    if not isinstance(params, dict):
        raise ToolFailure("arguments", "`params` must be an object of numbers or an inspector query string")
    parts: list[str] = []
    for name, value in params.items():
        if not isinstance(name, str) or not name or any(c in name for c in "?&="):
            raise ToolFailure("arguments", f"inspector parameter name `{name}` is not valid")
        if isinstance(value, list):
            numbers = [parameter_number(item) for item in value]
            if not numbers or any(item is None for item in numbers):
                raise ToolFailure("arguments", f"inspector parameter `{name}` must be a number or a list of numbers")
            parts.append(f"{name}={','.join(item for item in numbers if item is not None)}")
        else:
            number = parameter_number(value)
            if number is None:
                raise ToolFailure("arguments", f"inspector parameter `{name}` must be a number or a list of numbers")
            parts.append(f"{name}={number}")
    return "&".join(parts)


def node_list(value: object) -> list[str]:
    if value is None:
        return []
    if isinstance(value, str):
        nodes = [part.strip() for part in value.split(",") if part.strip()]
    elif isinstance(value, list):
        nodes = []
        for item in value:
            if not isinstance(item, str) or not item.strip():
                raise ToolFailure("arguments", "`nodes` must be a list of non-empty strings")
            nodes.append(item.strip())
    else:
        raise ToolFailure("arguments", "`nodes` must be a list of node names")
    if any(any(c in node for c in "@:,") for node in nodes):
        raise ToolFailure("arguments", "a node name cannot contain `@`, `:`, or `,`")
    return nodes


def snapshot_page(base: str, demo: str | None, nodes: list[str]) -> str:
    if demo is not None and any(c in demo for c in "@:?"):
        raise ToolFailure("arguments", "`demo` cannot contain `@`, `:`, or `?`")
    page = base + (f":{demo}" if demo else "")
    return page + (f"@{','.join(nodes)}" if nodes else "")


def standalone_catalog() -> dict[str, Object]:
    demo = {"type": "string", "description": "the demonstration's key (default: the investigation's first)"}
    nodes = {
        "type": "array",
        "items": {"type": "string"},
        "description": "frame-graph nodes to call out on the image",
    }
    image_note = " Opens its own offscreen viewer, leaving the open demonstration unchanged."
    return {
        "frame_graph": {
            "name": "frame_graph",
            "description": "Return an installed investigation's frame as a render graph: passes in order, each "
            "pass's reads and writes, resources and their lifetimes, culled nodes, and the WGSL check (the same "
            "as `graph --json`). Needs no open demonstration.",
            "inputSchema": {
                "type": "object",
                "properties": {"package": PACKAGE_SCHEMA},
                "required": ["package"],
                "additionalProperties": False,
            },
        },
        "inspect": {
            "name": "inspect",
            "description": "Render a PNG of a frame-graph resource right after a node, as the "
            "`viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&...]` page shows it. `params` maps "
            "inspector parameter names to a number or a nonempty list of numbers, or is a query string." + image_note,
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": PACKAGE_SCHEMA,
                    "node": NODE_SCHEMA,
                    "resource": {"type": "string", "description": "a resource of the frame graph"},
                    "show": {"type": "string", "description": "the inspector visualizer name (e.g. color, depth)"},
                    "params": INSPECT_PARAMS_SCHEMA,
                },
                "required": ["package", "node", "resource"],
                "additionalProperties": False,
            },
        },
        "dag": {
            "name": "dag",
            "description": "Render a PNG of the frame graph as a DAG with each pass's result on its card (the "
            "`viewer-dag` page), calling out the given nodes." + image_note,
            "inputSchema": {
                "type": "object",
                "properties": {"package": PACKAGE_SCHEMA, "demo": demo, "nodes": nodes},
                "required": ["package"],
                "additionalProperties": False,
            },
        },
        "graph_resources": {
            "name": "graph_resources",
            "description": "Render a PNG of every resource of the frame as a card, as the frame leaves it (the "
            "`viewer-resources` page), calling out the given nodes." + image_note,
            "inputSchema": {
                "type": "object",
                "properties": {"package": PACKAGE_SCHEMA, "demo": demo, "nodes": nodes},
                "required": ["package"],
                "additionalProperties": False,
            },
        },
        "pass_source": {
            "name": "pass_source",
            "description": "Return the WGSL a frame-graph pass is compiled from as text: its entry points and the "
            "declarations they use, each piece under its file and line, as the full-screen DAG's source view "
            "shows it. Needs no open demonstration.",
            "inputSchema": {
                "type": "object",
                "properties": {"package": PACKAGE_SCHEMA, "node": NODE_SCHEMA},
                "required": ["package", "node"],
                "additionalProperties": False,
            },
        },
        "performance": {
            "name": "performance",
            "description": "Measure an installed investigation's frame in an offscreen session and return the "
            "RPC `perf` view: opens and settles the demonstration, draws 60 more frames, then reports each pass's "
            "mean and p95 over up to the latest 30 measured frames, its last measured time, the collected frame "
            "GPU totals, and recent wall-clock frame intervals. Leaves the open demonstration unchanged.",
            "inputSchema": {
                "type": "object",
                "properties": {"package": PACKAGE_SCHEMA, "demo": demo},
                "required": ["package"],
                "additionalProperties": False,
            },
        },
    }


def add_tool(tools: dict[str, Object], name: str, tool: Object) -> None:
    if name in tools:
        raise RuntimeError(f"duplicate MCP tool name `{name}`")
    tools[name] = tool


def catalog(rpc: Rpc) -> dict[str, Object]:
    reply = rpc.request("describe", {})
    if "error" in reply:
        raise RuntimeError(encode(reply["error"]))
    tools = standalone_catalog()
    available = {m["name"]: m for m in reply["result"]["methods"] if m["available"]}
    for name, key in METHODS.items():
        if key not in available:
            continue
        method = available[key]
        schema = method["params"]
        description = method["description"]
        if method["needsSession"]:
            description += " Call session_open first."
        if key == "read":
            schema["properties"].pop("format")
            description = "Return a PNG image of the requested target. Call session_open first."
        add_tool(tools, name, {"name": name, "description": description, "inputSchema": schema})
    return tools


def content(value: object, failed: bool = False) -> Object:
    return {"content": [{"type": "text", "text": encode(value)}], "isError": failed}


def text_content(value: str) -> Object:
    return {"content": [{"type": "text", "text": value}], "isError": False}


def call(rpc: Rpc, method: str, args: Object) -> Object:
    if method == "read":
        if "format" in args:
            return content("session_read always returns PNG", True)
        args = {"maxSide": 1024, **args, "format": "png"}
    reply = rpc.request(method, args)
    if "error" in reply:
        return content(reply["error"], True)
    result = reply["result"]
    if method == "read":
        data = result.pop("data")
        response = content(result)
        response["content"].append({"type": "image", "mimeType": "image/png", "data": data})
        return response
    return content(result)


def error(code: int, message: str) -> Object:
    return {"error": {"code": code, "message": message}}


class Server:
    def __init__(self, rpc: Rpc, cli: Cli | None = None) -> None:
        self.rpc = rpc
        self._temp = None
        if cli is None:
            self._temp = tempfile.TemporaryDirectory(prefix="render-lab-mcp-")
            self.cli = Cli(self._temp.name)
        else:
            self.cli = cli
        self.tools = catalog(rpc)
        self.initialized = False
        self.ready = False

    def close(self) -> None:
        close = getattr(self.cli, "close", None)
        if close is not None:
            close()
        if self._temp is not None:
            self._temp.cleanup()
            self._temp = None

    def call_standalone(self, name: str, args: Object) -> Object:
        try:
            if name == "frame_graph":
                check_args(args, ("package",))
                package = string_arg(args, "package")
                return content(self.cli.json(["graph", "--json"], package, allow_error_json=True))
            if name == "pass_source":
                check_args(args, ("package", "node"))
                package = string_arg(args, "package")
                node = string_arg(args, "node")
                return text_content(self.cli.text(["pass-source", "--", node], package))
            if name == "performance":
                check_args(args, ("package", "demo"))
                package = string_arg(args, "package")
                demo = optional_string(args, "demo")
                command = ["performance", "--json"] + (["--demo", demo] if demo else [])
                return content(self.cli.json(command, package))
            if name == "inspect":
                return self.tool_inspect(args)
            if name in ("dag", "graph_resources"):
                return self.tool_graph_page(name, args)
            raise ToolFailure("unknown-tool", f"no standalone tool `{name}`")
        except ToolFailure as exc:
            return content(exc.payload(), True)

    def tool_inspect(self, args: Object) -> Object:
        check_args(args, ("package", "node", "resource", "show", "params"))
        package = string_arg(args, "package")
        node = string_arg(args, "node")
        resource = string_arg(args, "resource")
        show = optional_string(args, "show")
        params = args.get("params")
        for key, value in (("node", node), ("resource", resource)):
            if any(c in value for c in "/?&=@:"):
                raise ToolFailure("arguments", f"`{key}` cannot contain `/`, `?`, `&`, `=`, `@`, or `:`")
        if show is not None and any(c in show for c in "/?&="):
            raise ToolFailure("arguments", "`show` cannot contain `/`, `?`, `&`, or `=`")
        query = format_params(params)
        spec = f"{node}.{resource}" + (f"/{show}" if show else "") + (f"?{query}" if query else "")
        page = "viewer-inspect:" + spec
        metadata, data = self.cli.snapshot(package, page, "inspect")
        metadata.update({"package": package, "node": node, "resource": resource})
        if show is not None:
            metadata["show"] = show
        if params is not None:
            metadata["params"] = params
        return png_content(metadata, data)

    def tool_graph_page(self, name: str, args: Object) -> Object:
        check_args(args, ("package", "demo", "nodes"))
        package = string_arg(args, "package")
        demo = optional_string(args, "demo")
        nodes = node_list(args.get("nodes"))
        page = snapshot_page("viewer-dag" if name == "dag" else "viewer-resources", demo, nodes)
        metadata, data = self.cli.snapshot(package, page, name)
        metadata["package"] = package
        if demo is not None:
            metadata["demo"] = demo
        if nodes:
            metadata["nodes"] = nodes
        return png_content(metadata, data)

    def handle(self, method: str, params: Object) -> Object:
        if method == "ping":
            return {"result": {}}
        if method == "initialize" and not self.initialized:
            version = params.get("protocolVersion")
            if not isinstance(version, str):
                return error(-32602, "Expected protocolVersion")
            self.initialized = True
            return {"result": {
                "protocolVersion": version if version in VERSIONS else VERSIONS[0],
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "render-lab", "version": os.environ["RENDER_LAB_VERSION"]},
            }}
        if not self.ready:
            return error(-32600, "Complete initialization first")
        if method == "tools/list":
            return {"result": {"tools": list(self.tools.values())}}
        if method != "tools/call":
            return error(-32601, "Unknown method")
        name, args = params.get("name"), params.get("arguments", {})
        if not isinstance(name, str) or name not in self.tools or not isinstance(args, dict):
            return error(-32602, "Expected a listed tool name and an arguments object")
        if name in STANDALONE_NAMES:
            return {"result": self.call_standalone(name, args)}
        key = METHODS[name]
        return {"result": call(self.rpc, key, args)}

    def respond(self, line: bytes) -> Object | None:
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
            if method == "notifications/initialized" and self.initialized:
                self.ready = True
            return None
        if type(request["id"]) not in (int, str):
            return response | error(-32600, "Expected an integer or string ID")
        response["id"] = request["id"]
        params = request.get("params", {})
        if not isinstance(params, dict):
            return response | error(-32602, "Expected an object")
        try:
            return response | self.handle(method, params)
        except (RuntimeError, OSError, ValueError) as exc:
            return response | error(-32603, str(exc))


def main() -> None:
    rpc = Rpc()
    server: Server | None = None
    try:
        server = Server(rpc)
        for line in sys.stdin.buffer:
            response = server.respond(line)
            if response is not None:
                print(encode(response), flush=True)
    finally:
        if server is not None:
            server.close()
        rpc.close()


if __name__ == "__main__":
    main()
