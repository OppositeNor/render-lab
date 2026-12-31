"""Frame graph, pass source, inspection and performance tools."""

import json
import math
from pathlib import Path
import struct

from . import Context, Object, Registry, images, utils

CLI_TIMEOUT = 300.0
PACKAGE_SCHEMA = {
    "type": "string",
    "minLength": 1,
    "description": "the package, or `<package>:<engine>/<feature>`",
}
NODE_SCHEMA = {
    "type": "string",
    "minLength": 1,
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


def check_blank(**values: object) -> None:
    for key, value in values.items():
        if isinstance(value, str) and not value.strip():
            raise ValueError(f"`{key}` must not be blank")


def node_list(value: object) -> list[str]:
    if value is None:
        return []
    if not isinstance(value, list):
        raise ValueError("`nodes` must be a list of node names")
    nodes: list[str] = []
    for item in value:
        if not isinstance(item, str) or not item.strip():
            raise ValueError("`nodes` must be a list of non-empty strings")
        nodes.append(item.strip())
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


def snapshot_image(ctx: Context, page: str, package: str, metadata: Object) -> Object:
    path = ctx.snapshot(page, package)
    width, height = png_size(path.read_bytes(), path)
    return images(
        [path],
        {"page": page, "package": package, **metadata, "width": width, "height": height},
    )


def frame_graph(ctx: Context, args: Object) -> Object:
    check_blank(package=args["package"])
    child = utils.run_cli("graph", "--json", package=args["package"], timeout=CLI_TIMEOUT, env=ctx.env)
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


def pass_source(ctx: Context, args: Object) -> Object:
    check_blank(package=args["package"], node=args["node"])
    source = ctx.cli("pass-source", "--", args["node"], package=args["package"], timeout=CLI_TIMEOUT)
    return {"content": [{"type": "text", "text": source}], "isError": False}


def performance(ctx: Context, args: Object) -> Object:
    check_blank(package=args["package"])
    command = ["performance", "--json"]
    demo = args.get("demo")
    if demo is not None:
        check_blank(demo=demo)
        command.extend(["--demo", demo])
    return utils.content(json.loads(ctx.cli(*command, package=args["package"], timeout=CLI_TIMEOUT)))


def inspector_page(args: Object) -> str:
    package = args["package"]
    node = args["node"]
    resource = args["resource"]
    show = args.get("show")
    check_blank(package=package, node=node, resource=resource)
    if show is not None:
        check_blank(show=show)
    for key, value in (("node", node), ("resource", resource)):
        if any(c in value for c in "/?&=@:"):
            raise ValueError(f"`{key}` cannot contain `/`, `?`, `&`, `=`, `@`, or `:`")
    if show is not None and any(c in show for c in "/?&="):
        raise ValueError("`show` cannot contain `/`, `?`, `&`, or `=`")
    query = format_params(args.get("params"))
    spec = f"{node}.{resource}" + (f"/{show}" if show else "") + (f"?{query}" if query else "")
    return "viewer-inspect:" + spec


def inspect(ctx: Context, args: Object) -> Object:
    page = inspector_page(args)
    metadata: Object = {"node": args["node"], "resource": args["resource"]}
    if "show" in args:
        metadata["show"] = args["show"]
    if "params" in args:
        metadata["params"] = args["params"]
    return snapshot_image(ctx, page, args["package"], metadata)


def graph_page_image(ctx: Context, name: str, args: Object) -> Object:
    package = args["package"]
    demo = args.get("demo")
    check_blank(package=package)
    if demo is not None:
        check_blank(demo=demo)
    nodes = node_list(args.get("nodes"))
    page = snapshot_page("viewer-dag" if name == "dag" else "viewer-resources", demo, nodes)
    metadata: Object = {}
    if demo is not None:
        metadata["demo"] = demo
    if nodes:
        metadata["nodes"] = nodes
    return snapshot_image(ctx, page, package, metadata)


def dag(ctx: Context, args: Object) -> Object:
    return graph_page_image(ctx, "dag", args)


def graph_resources(ctx: Context, args: Object) -> Object:
    return graph_page_image(ctx, "graph_resources", args)


def register(registry: Registry) -> None:
    demo = {"type": "string", "minLength": 1,
            "description": "the demonstration's key (default: the investigation's first)"}
    nodes = {"type": "array", "items": {"type": "string", "minLength": 1},
             "description": "frame-graph nodes to call out on the image"}
    image_note = " Opens its own offscreen viewer, leaving the open demonstration unchanged."
    page_schema = utils.parameters(["package"], package=PACKAGE_SCHEMA, demo=demo, nodes=nodes)
    registry.add(
        "frame_graph",
        "Return an installed investigation's frame as a render graph: passes in order, each pass's reads and "
        "writes, resources and their lifetimes, culled nodes, and the WGSL check (the same as `graph --json`). "
        "Needs no open demonstration.",
        utils.parameters(["package"], package=PACKAGE_SCHEMA),
        frame_graph, gpu=False,
    )
    registry.add(
        "inspect",
        "Render a PNG of a frame-graph resource right after a node, as the "
        "`viewer-inspect:<node>.<resource>[/<show>][?<param>=<value>&...]` page shows it. `params` maps "
        "inspector parameter names to a number or a nonempty list of numbers, or is a query string." + image_note,
        utils.parameters(
            ["package", "node", "resource"],
            package=PACKAGE_SCHEMA,
            node=NODE_SCHEMA,
            resource={"type": "string", "minLength": 1, "description": "a resource of the frame graph"},
            show={"type": "string", "minLength": 1,
                  "description": "the inspector visualizer name (e.g. color, depth)"},
            params=INSPECT_PARAMS_SCHEMA,
        ),
        inspect, gpu=True,
    )
    registry.add(
        "dag",
        "Render a PNG of the frame graph as a DAG with each pass's result on its card (the `viewer-dag` page), "
        "calling out the given nodes." + image_note,
        page_schema, dag, gpu=True,
    )
    registry.add(
        "graph_resources",
        "Render a PNG of every resource of the frame as a card, as the frame leaves it (the `viewer-resources` "
        "page), calling out the given nodes." + image_note,
        page_schema, graph_resources, gpu=True,
    )
    registry.add(
        "pass_source",
        "Return the WGSL a frame-graph pass is compiled from as text: its entry points and the declarations they "
        "use, each piece under its file and line, as the full-screen DAG's source view shows it. Needs no open "
        "demonstration.",
        utils.parameters(["package", "node"], package=PACKAGE_SCHEMA, node=NODE_SCHEMA),
        pass_source, gpu=False,
    )
    registry.add(
        "performance",
        "Measure an installed investigation's frame in an offscreen session and return the RPC `perf` view: "
        "opening settles 16 frames with timing already on, then 60 more frames are drawn; per-pass mean and p95 "
        "cover up to the latest 30 measured frames, `lastMs` is the last measured frame, and `totalsMs` and "
        "`framesMs` hold the collected frame GPU totals and recent wall-clock intervals. Leaves the open "
        "demonstration unchanged.",
        utils.parameters(["package"], package=PACKAGE_SCHEMA, demo=demo),
        performance, gpu=True,
    )
