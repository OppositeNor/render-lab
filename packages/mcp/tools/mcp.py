"""A stdio MCP server for one private Render Lab RPC session."""

import importlib.util
import json
import math
import os
from pathlib import Path
import struct
import sys
import tempfile

# The isolated Python launcher omits the script directory from the import path.
spec = importlib.util.spec_from_file_location("mcp_utils", Path(__file__).with_name("mcp_utils.py"))
assert spec and spec.loader
utils = importlib.util.module_from_spec(spec)
spec.loader.exec_module(utils)

Object = utils.Object
Rpc = utils.Rpc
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


def check_args(args: Object, allowed: tuple[str, ...]) -> None:
    unknown = sorted(set(args) - set(allowed))
    if unknown:
        raise ValueError(f"unknown argument(s): {', '.join(unknown)}")


def string_arg(args: Object, key: str) -> str:
    value = args.get(key)
    if not isinstance(value, str) or not value:
        raise ValueError(f"`{key}` must be a non-empty string")
    return value


def optional_string(args: Object, key: str) -> str | None:
    value = args.get(key)
    if value is None:
        return None
    if not isinstance(value, str) or not value:
        raise ValueError(f"`{key}` must be a non-empty string")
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
        raise ValueError("`params` must be an object of numbers or an inspector query string")
    parts: list[str] = []
    for name, value in params.items():
        if not isinstance(name, str) or not name or any(c in name for c in "?&="):
            raise ValueError(f"inspector parameter name `{name}` is not valid")
        if isinstance(value, list):
            numbers = [parameter_number(item) for item in value]
            if not numbers or any(item is None for item in numbers):
                raise ValueError(f"inspector parameter `{name}` must be a number or a list of numbers")
            parts.append(f"{name}={','.join(item for item in numbers if item is not None)}")
        else:
            number = parameter_number(value)
            if number is None:
                raise ValueError(f"inspector parameter `{name}` must be a number or a list of numbers")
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
                raise ValueError("`nodes` must be a list of non-empty strings")
            nodes.append(item.strip())
    else:
        raise ValueError("`nodes` must be a list of node names")
    if any(any(c in node for c in "@:,") for node in nodes):
        raise ValueError("a node name cannot contain `@`, `:`, or `,`")
    return nodes


def snapshot_page(base: str, demo: str | None, nodes: list[str]) -> str:
    if demo is not None and any(c in demo for c in "@:?"):
        raise ValueError("`demo` cannot contain `@`, `:`, or `?`")
    page = base + (f":{demo}" if demo else "")
    return page + (f"@{','.join(nodes)}" if nodes else "")


def png_size(data: bytes, path: Path) -> tuple[int, int]:
    if len(data) < 24 or data[:8] != b"\x89PNG\r\n\x1a\n" or data[12:16] != b"IHDR":
        raise ValueError(f"`{path}` is not a PNG")
    width, height = struct.unpack(">II", data[16:24])
    return int(width), int(height)


def standalone_catalog() -> dict[str, Object]:
    demo = {"type": "string", "description": "the demonstration's key (default: the investigation's first)"}
    nodes = {
        "type": "array",
        "items": {"type": "string"},
        "description": "frame-graph nodes to call out on the image",
    }
    image_note = " Opens its own offscreen viewer, leaving the open demonstration unchanged."
    tools: dict[str, Object] = {}
    utils.add_tool(
        tools, "frame_graph",
        "Return an installed investigation's frame as a render graph: passes in order, each pass's reads and "
        "writes, resources and their lifetimes, culled nodes, and the WGSL check (the same as `graph --json`). "
        "Needs no open demonstration.",
        utils.parameters(["package"], package=PACKAGE_SCHEMA),
    )
    utils.add_tool(
        tools, "inspect",
        "Render a PNG of a frame-graph resource right after a node, as the "
        "`viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&...]` page shows it. `params` maps "
        "inspector parameter names to a number or a nonempty list of numbers, or is a query string." + image_note,
        utils.parameters(
            ["package", "node", "resource"],
            package=PACKAGE_SCHEMA,
            node=NODE_SCHEMA,
            resource={"type": "string", "description": "a resource of the frame graph"},
            show={"type": "string", "description": "the inspector visualizer name (e.g. color, depth)"},
            params=INSPECT_PARAMS_SCHEMA,
        ),
    )
    page_schema = utils.parameters(["package"], package=PACKAGE_SCHEMA, demo=demo, nodes=nodes)
    utils.add_tool(
        tools, "dag",
        "Render a PNG of the frame graph as a DAG with each pass's result on its card (the `viewer-dag` page), "
        "calling out the given nodes." + image_note,
        page_schema,
    )
    utils.add_tool(
        tools, "graph_resources",
        "Render a PNG of every resource of the frame as a card, as the frame leaves it (the `viewer-resources` "
        "page), calling out the given nodes." + image_note,
        page_schema,
    )
    utils.add_tool(
        tools, "pass_source",
        "Return the WGSL a frame-graph pass is compiled from as text: its entry points and the declarations "
        "they use, each piece under its file and line, as the full-screen DAG's source view shows it. Needs no "
        "open demonstration.",
        utils.parameters(["package", "node"], package=PACKAGE_SCHEMA, node=NODE_SCHEMA),
    )
    utils.add_tool(
        tools, "performance",
        "Measure an installed investigation's frame in an offscreen session and return the RPC `perf` view: "
        "opens and settles the demonstration, draws 60 more frames, then reports each pass's mean and p95 over "
        "up to the latest 30 measured frames, its last measured time, the collected frame GPU totals, and recent "
        "wall-clock frame intervals. Leaves the open demonstration unchanged.",
        utils.parameters(["package"], package=PACKAGE_SCHEMA, demo=demo),
    )
    return tools


def catalog(rpc: Rpc) -> dict[str, Object]:
    reply = rpc.request("describe", {})
    if "error" in reply:
        raise RuntimeError(utils.encode(reply["error"]))
    tools = standalone_catalog()
    available = {m["name"]: m for m in reply["result"]["methods"] if m["available"]}
    for name, key in METHODS.items():
        if key not in available:
            continue
        utils.add_session_tool(tools, name, available[key])
    return tools


def call(rpc: Rpc, method: str, args: Object) -> Object:
    if method == "read":
        if "format" in args:
            return utils.content("session_read always returns PNG", True)
        args = {"maxSide": 1024, **args, "format": "png"}
    reply = rpc.request(method, args)
    if "error" in reply:
        return utils.content(reply["error"], True)
    result = reply["result"]
    if method == "read":
        data = result.pop("data")
        response = utils.content(result)
        response["content"].append(utils.png_block(data))
        return response
    return utils.content(result)


def frame_graph_report(package: str) -> Object:
    child = utils.run_cli("graph", "--json", package=package, timeout=CLI_TIMEOUT)
    stdout = child.stdout.decode("utf-8", errors="replace")
    report: Object | None = None
    if stdout.strip():
        try:
            value = json.loads(stdout)
        except (ValueError, RecursionError):
            value = None
        if isinstance(value, dict):
            report = value
    if report is not None:
        return utils.content(report)
    detail = child.stderr[-4096:].decode("utf-8", errors="replace").strip()
    if child.returncode:
        raise RuntimeError(f"Render Lab exited with {child.returncode}: {detail}")
    raise RuntimeError("graph --json did not print JSON")


def pass_source(package: str, node: str) -> Object:
    source = utils.cli("pass-source", "--", node, package=package, timeout=CLI_TIMEOUT)
    return {"content": [{"type": "text", "text": source}], "isError": False}


def performance_report(package: str, demo: str | None) -> Object:
    command = ["performance", "--json"] + (["--demo", demo] if demo else [])
    return utils.content(json.loads(utils.cli(*command, package=package, timeout=CLI_TIMEOUT)))


def inspect_image(root: Path, args: Object) -> Object:
    check_args(args, ("package", "node", "resource", "show", "params"))
    package = string_arg(args, "package")
    node = string_arg(args, "node")
    resource = string_arg(args, "resource")
    show = optional_string(args, "show")
    params = args.get("params")
    for key, value in (("node", node), ("resource", resource)):
        if any(c in value for c in "/?&=@:"):
            raise ValueError(f"`{key}` cannot contain `/`, `?`, `&`, `=`, `@`, or `:`")
    if show is not None and any(c in show for c in "/?&="):
        raise ValueError("`show` cannot contain `/`, `?`, `&`, or `=`")
    query = format_params(params)
    spec = f"{node}.{resource}" + (f"/{show}" if show else "") + (f"?{query}" if query else "")
    page = "viewer-inspect:" + spec
    path = utils.snapshot(root, page, package)
    data = path.read_bytes()
    width, height = png_size(data, path)
    metadata: Object = {
        "page": page, "package": package, "node": node, "resource": resource,
        "width": width, "height": height, "path": str(path),
    }
    if show is not None:
        metadata["show"] = show
    if params is not None:
        metadata["params"] = params
    response = utils.content(metadata)
    response["content"].append(utils.png_block(data))
    return response


def graph_page_image(root: Path, name: str, args: Object) -> Object:
    check_args(args, ("package", "demo", "nodes"))
    package = string_arg(args, "package")
    demo = optional_string(args, "demo")
    nodes = node_list(args.get("nodes"))
    page = snapshot_page("viewer-dag" if name == "dag" else "viewer-resources", demo, nodes)
    path = utils.snapshot(root, page, package)
    data = path.read_bytes()
    width, height = png_size(data, path)
    metadata: Object = {
        "page": page, "package": package, "width": width, "height": height, "path": str(path),
    }
    if demo is not None:
        metadata["demo"] = demo
    if nodes:
        metadata["nodes"] = nodes
    response = utils.content(metadata)
    response["content"].append(utils.png_block(data))
    return response


def standalone(root: Path, name: str, args: Object) -> Object:
    try:
        if name == "frame_graph":
            check_args(args, ("package",))
            return frame_graph_report(string_arg(args, "package"))
        if name == "pass_source":
            check_args(args, ("package", "node"))
            return pass_source(string_arg(args, "package"), string_arg(args, "node"))
        if name == "performance":
            check_args(args, ("package", "demo"))
            return performance_report(string_arg(args, "package"), optional_string(args, "demo"))
        if name == "inspect":
            return inspect_image(root, args)
        if name in ("dag", "graph_resources"):
            return graph_page_image(root, name, args)
        raise ValueError(f"unknown standalone tool `{name}`")
    except (RuntimeError, OSError, ValueError) as exc:
        return utils.content(str(exc), True)


class Server:
    def __init__(self, rpc: Rpc, root: Path) -> None:
        self.root = root
        self.rpc = rpc
        self.tools = catalog(rpc)
        self.initialized = False
        self.ready = False

    def handle(self, method: str, params: Object) -> Object:
        if method == "ping":
            return {"result": {}}
        if method == "initialize" and not self.initialized:
            version = params.get("protocolVersion")
            if not isinstance(version, str):
                return utils.error(-32602, "Expected protocolVersion")
            self.initialized = True
            return {"result": {
                "protocolVersion": utils.negotiate(version),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "render-lab", "version": os.environ["RENDER_LAB_VERSION"]},
            }}
        if not self.ready:
            return utils.error(-32600, "Complete initialization first")
        if method == "tools/list":
            return {"result": {"tools": list(self.tools.values())}}
        if method != "tools/call":
            return utils.error(-32601, "Unknown method")
        name, args = params.get("name"), params.get("arguments", {})
        if not isinstance(name, str) or name not in self.tools or not isinstance(args, dict):
            return utils.error(-32602, "Expected a listed tool name and an arguments object")
        if name in STANDALONE_NAMES:
            return {"result": standalone(self.root, name, args)}
        key = METHODS[name]
        return {"result": call(self.rpc, key, args)}

    def respond(self, line: bytes) -> Object | None:
        request = utils.parse(line)
        if "method" not in request:
            return request
        method = request["method"]
        if "id" not in request:
            if method == "notifications/initialized" and self.initialized:
                self.ready = True
            return None
        response = {"jsonrpc": "2.0", "id": request["id"]}
        params = request.get("params", {})
        try:
            return response | self.handle(method, params)
        except (RuntimeError, OSError, ValueError) as exc:
            return response | utils.error(-32603, str(exc))


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="render-lab-mcp-") as root:
        rpc = Rpc()
        try:
            server = Server(rpc, Path(root))
            for line in sys.stdin.buffer:
                response = server.respond(line)
                if response is not None:
                    print(utils.encode(response), flush=True)
        finally:
            rpc.close()


if __name__ == "__main__":
    main()
