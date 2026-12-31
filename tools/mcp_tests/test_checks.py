"""Run checks against temporary package sources and inline documents."""

import json
import os
from pathlib import Path
import shutil
import tempfile
import unittest

from packages.mcp.tools.features.checks import diagnostics
from tools.mcp_tests.support import McpTestCase, Object


class Checks(McpTestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.package = {"package": "godot_ssr"}

    def checkout(self, *investigations: str) -> dict[str, str]:
        packages = Path(__file__).resolve().parents[2] / "packages"
        names = ("render_lab", "mcp", *investigations)
        for name in names:
            shutil.copytree(packages / name, self.root / "packages" / name,
                            ignore=shutil.ignore_patterns("build", "__pycache__"))
        return {"RENDER_LAB_ONLY_PACKAGES": ",".join(names),
                "RENDER_LAB_ROOT": str(self.root), "RENDER_LAB_PACKAGES": str(self.root / "built")}

    def checked(self, name: str, args: Object, passed: bool, **env: str) -> Object:
        reply = self.tool(name, args, timeout=660 if name == "selftest" else 90, **env)
        self.assertIn("structuredContent", reply, reply)
        data = reply["structuredContent"]
        self.assertEqual(data, json.loads(reply["content"][0]["text"]))
        self.assertEqual(reply.get("isError", False), not passed, data["problems"] or data.get("stderr"))
        self.assertEqual(data["passed"], passed, str(data)[:500])
        self.assertEqual(bool(data["problems"]), not passed)
        return data

    def change_script(self, path: str, original: str, replacement: str) -> None:
        script = self.root / "packages" / path
        source = script.read_text(encoding="utf-8")
        self.assertIn(original, source)
        script.write_text(source.replace(original, replacement, 1), encoding="utf-8")

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "needs a GPU")
    def test_selftest(self) -> None:
        # Exercise the same investigation as the software Vulkan job's direct selftest.
        env = self.checkout("o3de_lighting")
        args = {"package": "o3de_lighting"}
        clean = self.checked("selftest", args, True, **env)
        self.assertTrue(clean["report"]["checks"])
        self.change_script("o3de_lighting/script/animations.lam", "cosineWave 0.5 -0.5", "cosineWave 0.5 -0.4")
        failure = self.checked("selftest", args, False, **env)
        self.assertFalse(failure["report"]["passed"])
        self.assertIn("Play animations", failure["problems"][0]["name"])

    def test_scripts(self) -> None:
        env = self.checkout("godot_ssr")
        clean = self.checked("script_check", self.package, True, **env)
        self.assertIn("click scene", str(clean["report"]))
        self.change_script("godot_ssr/script/logic.lam", "{setPickWidth 0.0}", "{setPickWidth unknownWidth}")
        issue = self.checked("script_check", self.package, False, **env)["problems"][0]
        self.assertEqual(Path(issue["file"]).name, "logic.lam")
        self.assertEqual(issue["line"], 20)
        self.assertIn("unknownWidth", issue["message"])

    def test_i18n(self) -> None:
        env = self.checkout("godot_ssr")
        self.checked("i18n_check", {}, True, **env)
        table = self.root / "packages/mcp/text/zh-CN.ftl"
        lines = table.read_text(encoding="utf-8").splitlines(True)
        table.write_text("".join(line for line in lines if not line.startswith("mcp-setup =")), encoding="utf-8")
        issue = self.checked("i18n_check", {}, False, **env)["problems"][0]
        self.assertEqual((issue["package"], issue["locale"], issue["key"]), ("mcp", "zh-CN", "mcp-setup"))

    def test_formulas(self) -> None:
        path = self.root / "math.ftl"
        args = {"files": [str(path)]}
        path.write_text('hello = { FORMULA("x+y") }', encoding="utf-8")
        self.checked("formulas", args, True)
        path.write_text('other = { FORMULA("x" }', encoding="utf-8")
        issue = self.checked("formulas", args, False)["problems"][0]
        self.assertEqual(Path(issue["file"]), path)
        self.assertTrue(issue["message"])

    def test_math(self) -> None:
        env = {"RENDER_LAB_ONLY_PACKAGES": "render_lab,mcp,godot_ssr,paper_ddgi"}
        path = self.root / "timeline.json"
        args = {"package": "paper_ddgi", "timeline": str(path)}
        beat = {"id": "one", "chapter": 1, "kind": "2d", "startFrame": 0, "frames": 1,
                "headline": "test", "captions": [], "math": "chebyshevMath"}
        timeline = {"fps": 30, "width": 640, "height": 360, "totalFrames": 1, "title": "Test",
                    "engineLabel": "", "beats": [beat], "keys": [],
                    "chapters": [{"number": 1, "title": "test", "startFrame": 0, "endFrame": 1}]}
        path.write_text(json.dumps(timeline), encoding="utf-8")
        self.checked("math_check", args | {"scene": beat["math"]}, True, **env)
        beat["math"] = "missingMath"
        path.write_text(json.dumps(timeline), encoding="utf-8")
        issue = self.checked("math_check", args, False, **env)["problems"][0]
        self.assertIn("missingMath", issue["scene"])
        self.assertIn("frame 0", issue["message"])
        path.write_text("\nx", encoding="utf-8")
        issue = self.checked("math_check", args, False, **env)["problems"][0]
        self.assertEqual(issue["line"], 2)

    def test_inputs_and_recovery(self) -> None:
        names = {"selftest", "script_check", "math_check", "formulas", "i18n_check", "story_check", "lamlet"}
        self.assertTrue(names <= self.tools().keys())
        invalid = [("story_check", self.package | {"document": {}, "timeline": {}}),
                   ("lamlet", {"mode": "ir", "keys": []}), ("formulas", {"files": []})]
        calls = invalid + [("story_check", self.package | {"document": "\nx"})]
        replies = self.exchange([{"id": i, "method": "tools/call", "params": {"name": name, "arguments": args}}
                                 for i, (name, args) in enumerate(calls, 1)])
        for reply in replies:
            self.assertTrue(reply["result"]["isError"])
        issue = replies[-1]["result"]["structuredContent"]["problems"][0]
        self.assertEqual((issue["line"], issue["column"]), (2, 1))

    def test_story(self) -> None:
        document = {"renderLabStory": 1, "cues": []}
        self.checked("story_check", self.package | {"document": document}, True)
        timeline = {"fps": 30, "width": 1280, "height": 720, "totalFrames": 0, "title": "test",
                    "engineLabel": "test", "chapters": [], "beats": [], "keys": [{"frame": 0}]}
        self.checked("story_check", self.package | {"timeline": json.dumps(timeline)}, True)
        source = {"file": "test.lam", "line": 9, "column": 2}
        document["cues"].append({"source": source, "key": {"params": {"noSuchValue": 1}}})
        issue = self.checked("story_check", self.package | {"document": document}, False)["problems"][0]
        self.assertEqual((issue["file"], issue["line"]), ("test.lam", 9))

    def test_mixed_diagnostics(self) -> None:
        errors = diagnostics("a range: missing key\ndocument.lam:4:2: unknown key\n    | badKey\n  note: expanded")
        self.assertEqual(errors, [{"message": "a range: missing key"},
                                  {"message": "unknown key", "file": "document.lam", "line": 4, "column": 2}])

    def test_lamlet(self) -> None:
        clean = self.checked("lamlet", {"mode": "ir", "document": "Hello."}, True)
        self.assertEqual(clean["report"]["lamletDoc"], 2)
        self.assertEqual(clean["report"]["blocks"][0]["inlines"][0]["at"]["file"], "document.lam")
        source = "$[Import* std]\n\n${unknownName 3}"
        issue = self.checked("lamlet", {"mode": "ir", "document": source}, False)["problems"][0]
        self.assertEqual((issue["file"], issue["line"]), ("document.lam", 3))
        key = {"name": "intensity", "kind": "float"}
        args = {"mode": "vocab", "name": "probe", "keys": [key]}
        self.assertIn("intensity", self.checked("lamlet", args, True)["report"])
        key["name"] = "map"
        self.assertGreater(self.checked("lamlet", args, False)["problems"][0]["line"], 0)
