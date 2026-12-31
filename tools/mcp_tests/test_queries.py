"""Cooked standalone features use the same release binary as the host."""

import json

from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab


class Queries(McpTestCase):
    def test_query_recovery(self) -> None:
        requests = [{"id": i, "method": "tools/call", "params": {"name": "query_values", "arguments": args}}
                    for i, args in enumerate(({}, {"package": "missing"}, {"package": "godot_ssr"}), 1)]
        missing, unknown, reply = self.exchange(requests)
        self.assertTrue(missing["result"]["isError"])
        self.assertTrue(unknown["result"]["isError"])
        expected = lab("--package", "godot_ssr", "values", "--json")
        self.assertEqual(expected.returncode, 0, expected.stderr)
        self.assertEqual(json.loads(reply["result"]["content"][0]["text"]), json.loads(expected.stdout))
