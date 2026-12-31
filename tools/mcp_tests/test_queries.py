"""Cooked standalone features use the same release binary as the host."""

import json
from pathlib import Path
import subprocess
from unittest.mock import patch

from packages.mcp.tools.features import Context, queries
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab


class Queries(McpTestCase):
    def test_loader_notices_allow_healthy_queries(self) -> None:
        ctx = Context(Path("."), {"RENDER_LAB_BIN": "selected"})
        notices = (
            "packages: built 1 resource(s) and 0 library(ies) into built\n"
            "packages: built/waiting/manifest.toml waits: `missing` is not installed\n"
            "packages: `bad name` was refused: invalid package ID\n"
            "packages: `broken` was refused: packages: broken/manifest.toml: parse: "
            "TOML parse error at line 1, column 5\n  |\n1 | id =\n  |     ^\nexpected a string\n\n"
            "packages: `optional`'s library waits: `dependency` waits\n"
            "packages: my packages/plugin/manifest.toml: library C:/bin/plugin.dll: not built\n"
            "packages: importer/manifest.toml: imports `plugin`, whose library was not loaded: not built\n"
        ).encode()
        child = subprocess.CompletedProcess([], 0, b"healthy  engine/demo  Demo\n", notices)
        with patch("subprocess.run", return_value=child):
            self.assertEqual(ctx.investigations(), [{"package": "healthy", "path": "engine/demo", "title": "Demo"}])
            child.stdout = b'[{"id":"waiting","status":"waiting"}]'
            self.assertEqual(json.loads(ctx.cli("packages", "--json"))[0]["status"], "waiting")
            child.stderr += b"packages: failed to read resources\n"
            with self.assertRaisesRegex(RuntimeError, "diagnostic: packages: failed to read resources"):
                ctx.cli("packages", "--json")
            child.returncode, child.stderr = 1, notices
            with self.assertRaisesRegex(RuntimeError, "exited with 1: packages:"):
                ctx.cli("--list")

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
