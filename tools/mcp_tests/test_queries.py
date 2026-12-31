"""Cooked standalone features use the same release binary as the host."""

import json
from pathlib import Path
import subprocess
from unittest.mock import patch

from packages.mcp.tools.features import Context, queries
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab


class Queries(McpTestCase):
    def test_graph_failure_keeps_report_and_diagnostics(self) -> None:
        ctx = Context(Path("."), {"RENDER_LAB_BIN": "selected"})
        report = {"problems": ["unknown pass"]}
        child = subprocess.CompletedProcess([], 1, json.dumps(report).encode(), b"mapping failed")
        with patch("subprocess.run", return_value=child) as run:
            result = queries.query("query_graph", ctx, {"package": "example"})
            self.assertTrue(result["isError"])
            self.assertEqual(json.loads(result["content"][0]["text"]),
                             {"exitCode": 1, "stderr": "mapping failed", "report": report})
            self.assertEqual(run.call_args.args[0], ["selected", "--package", "example", "graph", "--json"])
            child.stdout = b""
            failure = queries.query("query_graph", ctx, {"package": "example"})
            self.assertEqual(json.loads(failure["content"][0]["text"]), {"exitCode": 1, "stderr": "mapping failed"})
            child.returncode, child.stdout, child.stderr = 0, b"{}", b""
            self.assertEqual(queries.query("query_graph", ctx, {"package": "example"})["structuredContent"], {})

    def test_query_recovery(self) -> None:
        requests = [{"id": i, "method": "tools/call", "params": {"name": "query_values", "arguments": args}}
                    for i, args in enumerate(({}, {"package": "missing"}, {"package": "godot_ssr"}), 1)]
        missing, unknown, reply = self.exchange(requests)
        self.assertTrue(missing["result"]["isError"])
        self.assertTrue(unknown["result"]["isError"])
        expected = lab("--package", "godot_ssr", "values", "--json")
        self.assertEqual(expected.returncode, 0, expected.stderr)
        self.assertEqual(json.loads(reply["result"]["content"][0]["text"]), json.loads(expected.stdout))
