"""A stdio MCP server for one private Render Lab RPC session."""

import os
from pathlib import Path
import sys
import tempfile
from types import ModuleType

if __spec__ and __spec__.parent:
    from . import features, mcp_utils as utils
else:
    # The isolated launcher omits the script directory. Resolve relative imports only beside this script.
    package = ModuleType("_render_lab_mcp")
    package.__path__ = [str(Path(__file__).resolve().parent)]
    sys.modules[package.__name__] = package
    from _render_lab_mcp import features, mcp_utils as utils

Object = utils.Object
Rpc = utils.Rpc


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
    def __init__(self, rpc: Rpc, root: Path) -> None:
        self.rpc = rpc
        self.root = root
        reply = rpc.request("describe", {})
        if "error" in reply:
            raise RuntimeError(utils.encode(reply["error"]))
        self.registry = features.catalog(reply["result"]["methods"])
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
            return {"result": {"tools": list(self.registry.tools.values())}}
        if method != "tools/call":
            return utils.error(-32601, "Unknown method")
        name, args = params.get("name"), params.get("arguments", {})
        if not isinstance(name, str) or name not in self.registry.tools or not isinstance(args, dict):
            return utils.error(-32602, "Expected a listed tool name and an arguments object")
        result = self.registry.invoke(name, args, self.root)
        if isinstance(result, features.RpcCall):
            result = call(self.rpc, result.method, result.args)
        return {"result": result}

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
