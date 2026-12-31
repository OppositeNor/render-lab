"""Drive a cooked MCP feature over stdio using the release binary."""

import json
import unittest

from packages.mcp.tools.mcp_utils import Object
from tools.test_package_tools import mcp_session


class McpTestCase(unittest.TestCase):
    def exchange(self, requests: list[Object], *, timeout: int = 90, **env: str) -> list[Object]:
        ids = [0, *(request["id"] for request in requests), "end"]
        self.assertEqual(len(set(ids)), len(ids), "Use unique request IDs other than 0 and 'end'")
        messages = [
            {"method": "initialize", "id": 0, "params": {"protocolVersion": "2025-11-25"}},
            {"method": "notifications/initialized"},
            *requests,
            {"method": "ping", "id": "end"},
        ]
        lines = "".join(json.dumps({"jsonrpc": "2.0", **m}) + "\n" for m in messages)
        process = mcp_session(lines, len(ids), "mcp.mcp", timeout=timeout, **env)
        self.assertEqual(process.returncode, 0, process.stderr)
        replies = [json.loads(line) for line in process.stdout.splitlines()]
        self.assertCountEqual([reply["id"] for reply in replies if "id" in reply], ids)
        by_id = {reply["id"]: reply for reply in replies if "id" in reply}
        self.assertIn("result", by_id[0])
        self.assertEqual(by_id["end"]["result"], {})
        return [by_id[r["id"]] for r in requests]

    def tools(self, **env: str) -> dict[str, Object]:
        reply, = self.exchange([{"id": 1, "method": "tools/list"}], **env)
        return {tool["name"]: tool for tool in reply["result"]["tools"]}

    def tool(self, name: str, args: Object, *, timeout: int = 90, **env: str) -> Object:
        params = {"name": name, "arguments": args}
        reply, = self.exchange([{"id": 1, "method": "tools/call", "params": params}], timeout=timeout, **env)
        self.assertIn("result", reply, reply.get("error"))
        return reply["result"]
