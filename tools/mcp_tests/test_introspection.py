"""Compare each JSON listing with its text entries and the cooked MCP tool."""

import json
import math
import os
import unittest

from packages.mcp.tools.mcp_utils import Object
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import lab

PACKAGES = "render_lab,mcp,godot_ssr,godot_voxelgi,godot_sdfgi,godot_indirect,o3de_lighting,paper_restir"
ENV = {"RENDER_LAB_ONLY_PACKAGES": PACKAGES}


class Introspection(McpTestCase):
    def listing(self, name: str, package: str | None, *options: str, **fields: object) -> tuple[str, Object | list[Object]]:
        selector = ["--package", package] if package else []
        args = dict(fields)
        if package:
            args["package"] = package
        text = lab(*selector, name, *options, **ENV)
        encoded = lab(*selector, name, *options, "--json", **ENV)
        self.assertEqual(encoded.returncode, text.returncode, encoded.stderr)
        report = json.loads(encoded.stdout)
        result = self.tool("query_" + name, args, **ENV)
        self.assertEqual(result["isError"], bool(encoded.returncode), result["content"][0])
        actual = json.loads(result["content"][0]["text"])
        if encoded.returncode:
            # The installed series can have audience problems. The report must survive the failed check.
            self.assertTrue(report["problems"])
            self.assertEqual(actual["exitCode"], encoded.returncode)
            actual = actual["report"]
        self.assertEqual(actual, report)
        return text.stdout, report

    def test_choices(self) -> None:
        text, choices = self.listing("choices", "o3de_lighting")
        self.assertTrue(choices)
        lines = []
        for c in choices:
            options = ", ".join(f"{o['index']} {o['name']} ({o['text']})" for o in c["options"])
            lines.append(f"{c['name']}: {options}")
            if wgsl := c["wgsl"]:
                lines.append(f"    WGSL {wgsl['prefix']}_*, written to {wgsl['package']}'s {wgsl['file']}")
        self.assertEqual(text.splitlines(), lines)

    def test_actions(self) -> None:
        text, report = self.listing("actions", "godot_sdfgi")
        self.assertTrue(report["clicks"] and report["actions"])
        lines = []
        for item in report["clicks"] + report["actions"]:
            line = "click " + item["key"]
            if "args" in item:
                args = [a["key"] + ": " + a["kind"] + ("" if a["required"] else " (optional)") for a in item["args"]]
                line = item["key"] + "(" + ", ".join(args) + ")"
            lines.append(line + (" (a script's)" if item["script"] else ""))
            if item.get("doc"):
                lines.append("    " + item["doc"])
        self.assertEqual(text.splitlines(), lines)

    def test_clips(self) -> None:
        text, clips = self.listing("clips", "paper_restir")
        self.assertTrue(clips)
        lines = iter(text.splitlines())
        for clip in clips:
            self.assertEqual(next(lines), f"{clip['name']} ({clip['seconds']:.2f} s)")
            for track in clip["tracks"]:
                label, details = next(lines).split(": ", 1)
                self.assertEqual(label, "    " + track["label"])
                if track["kind"] == "keys":
                    for key, entry in zip(track["keys"], details.split(", "), strict=True):
                        time, value = entry.split(": ")
                        self.assertEqual(time, f"{key['at']:.2f} s")
                        self.assertTrue(math.isclose(float(value), key["value"], rel_tol=1e-6), entry)
                else:
                    prefix = "a motion " if track["kind"] == "motion" else ""
                    duration = f"{track['seconds']:.2f} s"
                    if track["kind"] == "run" and track["seconds"] <= 0:
                        duration = "ever"
                    self.assertEqual(details, f"{prefix}from {track['at']:.2f} s for {duration}")
        self.assertEqual(list(lines), [])

    def test_images(self) -> None:
        text, report = self.listing("images", "godot_sdfgi")
        self.assertTrue(report["images"] and report["annotations"] and report["kinds"])
        lines = iter(line for line in text.splitlines() if not line.startswith(" "))
        for image in report["images"]:
            self.assertEqual(next(lines), image["key"])
        for a in report["annotations"]:
            self.assertEqual(next(lines), a["kind"] + " " + a["key"])
        for kind in report["kinds"]:
            title, params = next(lines).split(": ", 1)
            width, height = kind["size"]
            shape = ", the viewport's shape" if kind["viewportAspect"] else ""
            self.assertEqual(title, f"kind {kind['key']} ({width}x{height}{shape}, {kind['module']} · {kind['entry']})")
            for param, entry in zip(kind["params"], params.split(", ") if params else [], strict=True):
                key, values = entry.split(" = ")
                self.assertEqual(key, param["key"])
                for value, default in zip(values.split(","), param["default"], strict=True):
                    self.assertTrue(math.isclose(float(value), default, rel_tol=1e-6), entry)
        self.assertEqual(list(lines), [])

    def test_knowledge(self) -> None:
        text, report = self.listing("knowledge", "godot_ssr", "--known", "gpu-frame,rt-fullscreen", "--levels",
                                    known=["gpu-frame", "rt-fullscreen"], levels=True)
        self.assertIn("level: " + ", ".join(report["level"]), text)
        self.assertIn("to teach: " + ", ".join(report["teach"]), text)
        self.assertIn(f"carries {report['carries']}", text)
        self.assertTrue(report["chapters"] and report["nearby"])
        chapters = [
            f"chapter {c['number']}: level {', '.join(c['level'])}; teaches {', '.join(c['teach'])}"
            for c in report["chapters"]
        ]
        nearby = [
            f"  {'+' if row['added'] else '-'}{row['topic']} ({row['carries']}): "
            f"level {row['level']}, to teach {row['teach']}"
            for row in report["nearby"]
        ]
        lines = text.splitlines()
        self.assertEqual([line for line in lines if line.startswith("chapter ")], chapters)
        self.assertEqual(lines[lines.index("nearby audiences (carries):") + 1:], nearby)

    def test_series(self) -> None:
        text, report = self.listing("series", None)
        self.assertTrue(report["series"])
        lines = []
        for series in report["series"]:
            lines.append(f"{series['package']}.{series['key']}: {series['title']} ({len(series['parts'])} parts)")
            for i, part in enumerate(series["parts"], 1):
                lines.append(f"  part {i}: {part['package']}: {part['title']} ({part['path']}), "
                             f"{part['timelines']} narrated timeline(s)")
                if k := part["knowledge"]:
                    lines.append(f"    teaches {k['teaches']} topic(s); its audience knows "
                                 f"{k['knownFromEarlierParts']} the parts before it taught")
                else:
                    lines.append("    no knowledge graph")
        lines.extend("problem: " + problem for problem in report["problems"])
        self.assertEqual(text.splitlines(), lines)

    def test_queries(self) -> None:
        tools = self.tools()
        package = "godot_ssr"
        for name, args, command in [
            ("query_resources", {}, ["resources", "--json"]),
            ("query_values", {"label": "view"}, ["values", "--json", "--label", "view"]),
            ("query_values", {"scope": "camera"}, ["values", "--json", "--scope", "camera"]),
            ("query_layout", {}, ["layout", "--json"]),
            ("query_story_keys", {}, ["story", "keys"]),
            ("query_story_schema", {}, ["story", "schema"]),
            ("query_text", {"lang": "zh-CN"}, ["text", package, "--locale", "zh-CN"]),
            ("script_stubs", {}, ["script", "stubs"]),
            ("script_stubs", {"name": "godot_ssr_values"}, ["script", "stubs", "godot_ssr_values"]),
        ]:
            with self.subTest(name=name, args=args):
                self.assertIn(name, tools)
                if name != "query_resources":
                    args["package"] = package
                    command = ["--package", package, *command]
                expected = lab(*command)
                self.assertEqual(expected.returncode, 0, expected.stderr)
                result = self.tool(name, args)
                self.assertFalse(result["isError"], result["content"][0])
                value = result["content"][0]["text"]
                if name == "script_stubs":
                    self.assertEqual(value.replace("\r\n", "\n"), expected.stdout)
                else:
                    self.assertEqual(json.loads(value), json.loads(expected.stdout))

    def test_package_reports_without_investigations(self) -> None:
        env = {"RENDER_LAB_ONLY_PACKAGES": "render_lab,mcp"}
        series = self.tool("query_series", {}, **env)
        self.assertEqual(series["structuredContent"], {"series": [], "problems": []})
        for package in ("render_lab", "mcp"):
            expected = lab("text", package, "--locale", "en", **env)
            self.assertEqual(expected.returncode, 0, expected.stderr)
            self.assertTrue(json.loads(expected.stdout))
            reply = self.tool("query_text", {"package": package, "lang": "en"}, **env)
            self.assertEqual(reply["structuredContent"], json.loads(expected.stdout))
        missing = self.tool("query_text", {"package": "unknown", "lang": "en"}, **env)
        self.assertTrue(missing["isError"])
        self.assertIn("no text table", missing["content"][0]["text"])

    def test_cli_package_reports_validate_explicit_selectors(self) -> None:
        for command in (("text", "godot_ssr", "--locale", "en"), ("series", "--json")):
            with self.subTest(command=command):
                valid = lab("--package", "godot_ssr:godot/ssr", *command)
                self.assertEqual(valid.returncode, 0, valid.stderr)
                self.assertEqual(valid.stdout, lab(*command).stdout)
                for selector in ("godot_ssr:wrong/path", "missing-investigation"):
                    invalid = lab("--package", selector, *command)
                    self.assertNotEqual(invalid.returncode, 0, selector)
                    self.assertIn(selector, invalid.stderr)
                    self.assertEqual(invalid.stdout, "")

    def test_qualified_text_selector(self) -> None:
        expected = lab("text", "godot_ssr", "--locale", "en")
        args = {"package": "godot_ssr:godot/ssr", "lang": "en"}
        self.assertEqual(self.tool("query_text", args)["structuredContent"], json.loads(expected.stdout))
        self.assertTrue(self.tool("query_text", dict(args, package="godot_ssr:wrong/path"))["isError"])

    def test_invalid_calls_then_recovery(self) -> None:
        package = {"package": "godot_ssr"}
        calls = [
            ("query_resources", package), ("query_values", dict(package, scope=1)),
            ("query_text", package), ("query_text", dict(package, lang="--help")),
            ("script_stubs", dict(package, name="--help")),
            ("query_knowledge", dict(package, known=["unknown-topic"])),
            ("query_knowledge", dict(package, levels=1)), ("query_knowledge", package),
        ]
        replies = self.exchange([{"id": i, "method": "tools/call", "params": {"name": name, "arguments": args}}
                                 for i, (name, args) in enumerate(calls, 1)])
        for reply in replies[:-1]:
            self.assertTrue(reply["result"]["isError"], reply)
        self.assertFalse(replies[-1]["result"]["isError"])
        self.assertNotIn("nearby", replies[-1]["result"]["structuredContent"])

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    def test_open_camera_unchanged(self) -> None:
        calls = [("session_open", {"package": "godot_ssr", "width": 640, "height": 360}),
                 ("session_camera_get", {}), ("query_choices", {"package": "o3de_lighting"}),
                 ("session_camera_get", {})]
        replies = self.exchange([{"id": i, "method": "tools/call", "params": {"name": name, "arguments": args}}
                                 for i, (name, args) in enumerate(calls, 1)], **ENV)
        for reply in replies:
            self.assertFalse(reply["result"]["isError"], reply)
        self.assertEqual(replies[1]["result"], replies[-1]["result"])
