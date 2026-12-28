"""A stdio MCP server for one private Render Lab RPC session."""

import json
import os
import subprocess
import sys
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


def error(code: int, message: str) -> Object:
    return {"error": {"code": code, "message": message}}


class Server:
    def __init__(self, rpc: Rpc) -> None:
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
    try:
        server = Server(rpc)
        for line in sys.stdin.buffer:
            response = server.respond(line)
            if response is not None:
                print(encode(response), flush=True)
    finally:
        rpc.close()


if __name__ == "__main__":
    main()
