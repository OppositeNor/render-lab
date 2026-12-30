"""A stdio MCP server for one private Render Lab RPC session."""

import importlib.util
from io import BytesIO
import os
from pathlib import Path
import shutil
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


def catalog(rpc: Rpc) -> dict[str, Object]:
    reply = rpc.request("describe", {})
    if "error" in reply:
        raise RuntimeError(utils.encode(reply["error"]))
    tools = {}
    available = {m["name"]: m for m in reply["result"]["methods"] if m["available"]}
    for name, key in METHODS.items():
        if key not in available:
            continue
        utils.add_session_tool(tools, name, available[key])
    add_image_tools(tools)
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


def page_help() -> str:
    lines = iter(utils.cli("home", "--help").splitlines())
    for line in lines:
        if line.strip().startswith("--page "):
            # Keep the feature pages that the binary appends to the option's long help.
            description = []
            for line in lines:
                if line.lstrip().startswith("-"):
                    break
                description.extend(line.split())
            return " ".join(description)
    raise RuntimeError("Missing --page in Render Lab home --help")


def add_image_tools(tools: dict[str, Object]) -> None:
    string = {"type": "string", "minLength": 1}
    dimension = {"type": "integer", "minimum": 64, "maximum": 8192}
    preview = {"type": "integer", "minimum": 1,
               "description": "Limit the longest returned side in pixels. Originals stay full size."}
    page = dict(page=string, package=string, width=dimension, height=dimension)
    source = {"oneOf": [utils.parameters(["page"], **page), {**string, "description": "Local PNG path"}]}
    frames = {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 0}}
    size = {**string, "description": "WIDTHxHEIGHT or a render preset such as 720p"}

    utils.add_tool(tools, "snapshot", "Render an offscreen PNG. MCP excludes viewer-remote and "
                   "select-download-install from the CLI pages. " + page_help(),
                   utils.parameters(["page"], **page, max_side=preview))
    utils.add_tool(tools, "demo", "Render viewer:<demo> for an installed investigation.",
                   utils.parameters(["package", "demo"], package=string, demo=string, max_side=preview))
    utils.add_tool(tools, "timeline_frames", "Render zero-based frames from a local timeline JSON in request order.",
                   utils.parameters(["package", "timeline", "frames"], package=string, timeline=string,
                                    frames=frames, size=size, max_side=preview))
    utils.add_tool(tools, "compare", "Return A, B and their absolute pixel difference. Compare full-size RGBA "
                   "pixels from snapshots or local PNGs of equal dimensions and up to 8 bits per channel.",
                   utils.parameters(["a", "b"], a=source, b=source, max_side=preview))


def validate(value: object, schema: Object, key: str) -> None:
    if "oneOf" in schema:
        # Comparison inputs are either a path or the same arguments as a snapshot.
        snapshot, path = schema["oneOf"]
        schema = path if isinstance(value, str) else snapshot
    kind = schema["type"]
    if kind == "object" and isinstance(value, dict):
        for name in schema["required"]:
            if name not in value:
                raise ValueError(f"Missing {key}.{name}")
        for name, field in value.items():
            if name not in schema["properties"]:
                raise ValueError(f"Unknown {key}.{name}")
            validate(field, schema["properties"][name], f"{key}.{name}")
    elif kind == "array" and isinstance(value, list) and value:
        for item in value:
            validate(item, schema["items"], key + "[]")
    elif kind == "integer" and type(value) is int:
        if value < schema["minimum"] or value > schema.get("maximum", value):
            raise ValueError(f"{key} out of range")
    elif kind != "string" or not isinstance(value, str) or not value.strip():
        raise ValueError(f"Expected a nonempty {kind} for {key}")


def draw_frames(args: Object, directory: Path) -> list[Path]:
    frames = args["frames"]
    command = ["render", "--timeline", args["timeline"]]
    if "size" in args:
        command.extend(["--resolution", args["size"]])
    utils.cli(*command, "--snapshot", ",".join(map(str, frames)), "--snapshot-dir", str(directory),
              package=args["package"], timeout=180)
    paths = [directory / f"frame-{frame:06d}.png" for frame in frames]
    for frame, path in zip(frames, paths):
        if not path.is_file():
            raise ValueError(f"Timeline did not produce frame {frame}")
    return paths


def compare(args: Object, directory: Path, metadata: Object) -> list[Path]:
    from PIL import Image, ImageChops

    images = []
    paths = []
    for key in ("a", "b"):
        source = args[key]
        original = utils.snapshot(directory, **source) if isinstance(source, dict) else Path(source)
        if not original.is_file():
            raise ValueError(f"Expected a PNG file at {original}")
        try:
            with original.open("rb") as stream:
                # Read the IHDR bit depth before Pillow reduces 16-bit colour channels to 8 bits.
                header = stream.read(25)
                if header[12:16] == b"IHDR" and header[24:25] == b"\x10":
                    raise ValueError("16-bit PNGs are unsupported. Use up to 8 bits per channel.")
                stream.seek(0)
                with Image.open(stream, formats=["PNG"]) as image:
                    depth = header[24]
                    if image.mode == "L" and depth in (2, 4):
                        # Pillow expands grayscale samples to 8 bits but can leave tRNS at the source depth.
                        sample = image.info.get("transparency")
                        maximum = (1 << depth) - 1
                        if isinstance(sample, int) and 0 <= sample <= maximum:
                            image.info["transparency"] = sample * 255 // maximum
                    pixels = image.convert("RGBA")
        except (Image.DecompressionBombError, IndexError, OSError, SyntaxError, ValueError) as exc:
            raise ValueError(f"Cannot decode {original}: {exc}") from exc
        if isinstance(source, str):
            original = directory / f"{key}.png"
            pixels.save(original)
        images.append(pixels)
        paths.append(original)
    if images[0].size != images[1].size:
        raise ValueError(f"Image sizes differ: {images[0].size} and {images[1].size}")
    red, green, blue, alpha = ImageChops.difference(*images).split()
    # Count each pixel once and show a change in opacity in all three colour channels.
    channels = [ImageChops.lighter(channel, alpha) for channel in (red, green, blue)]
    mask = ImageChops.lighter(ImageChops.lighter(*channels[:2]), channels[2])
    metadata["different_pixels"] = sum(mask.histogram()[1:])
    diff = directory / "diff.png"
    Image.merge("RGB", channels).save(diff)
    return [*paths, diff]


def preview_png(path: Path, limit: int | None) -> bytes:
    if limit is None:
        return path.read_bytes()
    from PIL import Image

    with Image.open(path) as image:
        image.thumbnail((limit, limit))
        buffer = BytesIO()
        image.save(buffer, format="PNG")
        return buffer.getvalue()


def image_call(tool: Object, args: Object, root: Path) -> Object:
    name = tool["name"]
    directory = None
    try:
        validate(args, tool["inputSchema"], name)
        metadata: Object = {}
        if name in ("snapshot", "demo"):
            page = "viewer:" + args["demo"] if name == "demo" else args["page"]
            path = utils.snapshot(root, page, args.get("package"), width=args.get("width"), height=args.get("height"))
            directory = path.parent
            paths = [path]
        else:
            directory = Path(tempfile.mkdtemp(dir=root))
            if name == "compare":
                paths = compare(args, directory, metadata)
            else:
                paths = draw_frames(args, directory)
                metadata["frames"] = args["frames"]
        metadata["originals"] = [str(path) for path in paths]
        response = utils.content(metadata)
        response["content"].extend(utils.png_block(preview_png(path, args.get("max_side"))) for path in paths)
        return response
    except ImportError:
        message = "compare and max_side require Pillow in the Render Lab Python environment"
    except (RuntimeError, OSError, ValueError) as exc:
        message = str(exc)
    if directory is not None:
        shutil.rmtree(directory, ignore_errors=True)
    return utils.content(message, True)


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
        if name in METHODS:
            return {"result": call(self.rpc, METHODS[name], args)}
        return {"result": image_call(self.tools[name], args, self.root)}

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
    with tempfile.TemporaryDirectory(prefix="render-lab-") as root:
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
