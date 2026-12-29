"""A stdio MCP server for one private Render Lab RPC session."""

import importlib.util
import os
from pathlib import Path
import sys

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
    rpc = Rpc()
    try:
        server = Server(rpc)
        for line in sys.stdin.buffer:
            response = server.respond(line)
            if response is not None:
                print(utils.encode(response), flush=True)
    finally:
        rpc.close()


if __name__ == "__main__":
    main()
