"""A stdio MCP server for one private Render Lab RPC session."""

import base64
from io import BytesIO
import json
import os
from pathlib import Path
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


def encode(value: object) -> str:
    return json.dumps(value, allow_nan=False, separators=(",", ":"))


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


def catalog(rpc: Rpc) -> dict[str, Object]:
    reply = rpc.request("describe", {})
    if "error" in reply:
        raise RuntimeError(encode(reply["error"]))
    tools = {}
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
        tools[name] = {"name": name, "description": description, "inputSchema": schema}
    return tools


def content(value: object, failed: bool = False) -> Object:
    return {"content": [{"type": "text", "text": encode(value)}], "isError": failed}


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


def cli(*args: str) -> str:
    try:
        result = subprocess.run(
            [os.environ["RENDER_LAB_BIN"], *args], stdin=subprocess.DEVNULL,
            capture_output=True, encoding="utf-8", errors="replace", timeout=180,
        )
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError("Render Lab timed out after 180 seconds") from exc
    if result.returncode:
        raise RuntimeError(f"Render Lab exited with {result.returncode}: {result.stderr.strip()}")
    return result.stdout


def page_help() -> str:
    lines = iter(cli("home", "--help").splitlines())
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


def parameters(required: list[str], **properties: Object) -> Object:
    return {"type": "object", "properties": properties, "required": required, "additionalProperties": False}


def image_tools() -> dict[str, Object]:
    string = {"type": "string", "minLength": 1}
    dimension = {"type": "integer", "minimum": 1, "maximum": 8192}
    preview = {"type": "integer", "minimum": 1,
               "description": "Limit the longest returned side in pixels. Originals stay full size."}
    snapshot = parameters(["page"], page=string, package=string, width=dimension, height=dimension)
    source = {"oneOf": [snapshot, {**string, "description": "Local PNG path"}]}
    frames = {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 0}}
    tools = {}

    def add(name: str, description: str, schema: Object) -> None:
        schema["properties"]["max_side"] = preview
        tools[name] = {"name": name, "description": description, "inputSchema": schema}

    add("snapshot", "Render an offscreen PNG. " + page_help(),
        parameters(["page"], **snapshot["properties"]))
    add("demo", "Render viewer:<demo> for an installed investigation.",
        parameters(["package", "demo"], package=string, demo=string))
    add("timeline_frames", "Render zero-based frames from a local timeline JSON in request order.",
        parameters(["package", "timeline", "frames"], package=string, timeline=string, frames=frames,
                   size={**string, "description": "WIDTHxHEIGHT or a render preset such as 720p"}))
    add("compare", "Return A, B and their absolute pixel difference. Compare full-size RGBA pixels "
        "from snapshot arguments or local PNG paths of equal dimensions.", parameters(["a", "b"], a=source, b=source))
    return tools


def validate(value: Any, schema: Object, key: str) -> None:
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


def draw_page(args: Object, path: Path) -> Path:
    if args["page"] == "select-download-install":
        raise ValueError("Snapshots cannot install packages")
    command = ["--package", args["package"]] if "package" in args else []
    command += ["home", "--snapshot", str(path), "--page", args["page"]]
    for key in ("width", "height"):
        if key in args:
            command.extend(["--" + key, str(args[key])])
    cli(*command)
    return path


def draw_frames(args: Object, directory: Path) -> list[Path]:
    frames = args["frames"]
    command = ["--package", args["package"], "render", "--timeline", args["timeline"]]
    if "size" in args:
        command.extend(["--resolution", args["size"]])
    cli(*command, "--snapshot", ",".join(map(str, frames)), "--snapshot-dir", str(directory))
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
        path = directory / f"{key}.png"
        original = draw_page(source, path) if isinstance(source, dict) else Path(source)
        if not original.is_file():
            raise ValueError(f"Expected a PNG file at {original}")
        try:
            with Image.open(original, formats=["PNG"]) as image:
                pixels = image.convert("RGBA")
        except (Image.DecompressionBombError, IndexError, OSError, SyntaxError, ValueError) as exc:
            raise ValueError(f"Cannot decode {original}: {exc}") from exc
        if isinstance(source, str):
            pixels.save(path)
        images.append(pixels)
        paths.append(path)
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


def png_block(path: Path, limit: int | None) -> Object:
    if limit is None:
        data = path.read_bytes()
    else:
        from PIL import Image

        with Image.open(path) as image:
            image.thumbnail((limit, limit))
            buffer = BytesIO()
            image.save(buffer, format="PNG")
            data = buffer.getvalue()
    return {"type": "image", "mimeType": "image/png", "data": base64.b64encode(data).decode("ascii")}


def image_call(tool: Object, args: Object, root: str) -> Object:
    name = tool["name"]
    try:
        validate(args, tool["inputSchema"], name)
        directory = Path(tempfile.mkdtemp(dir=root))
        metadata: Object = {}
        if name == "compare":
            paths = compare(args, directory, metadata)
        elif name == "timeline_frames":
            paths = draw_frames(args, directory)
            metadata["frames"] = args["frames"]
        else:
            if name == "demo":
                args = {**args, "page": "viewer:" + args["demo"]}
            paths = [draw_page(args, directory / "snapshot.png")]
        metadata["originals"] = [str(path) for path in paths]
        response = content(metadata)
        response["content"].extend(png_block(path, args.get("max_side")) for path in paths)
        return response
    except ImportError:
        return content("compare and max_side require Pillow in the Render Lab Python environment", True)
    except (RuntimeError, OSError, ValueError) as exc:
        return content(str(exc), True)


def error(code: int, message: str) -> Object:
    return {"error": {"code": code, "message": message}}


class Server:
    def __init__(self, rpc: Rpc, root: str) -> None:
        self.root = root
        self.rpc = rpc
        self.tools = catalog(rpc)
        self.tools.update(image_tools())
        self.initialized = False
        self.ready = False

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
        if name in METHODS:
            return {"result": call(self.rpc, METHODS[name], args)}
        return {"result": image_call(self.tools[name], args, self.root)}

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
    try:
        with tempfile.TemporaryDirectory(prefix="render-lab-") as root:
            server = Server(rpc, root)
            for line in sys.stdin.buffer:
                response = server.respond(line)
                if response is not None:
                    print(encode(response), flush=True)
    finally:
        rpc.close()


if __name__ == "__main__":
    main()
