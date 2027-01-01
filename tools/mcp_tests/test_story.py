"""Compare the cooked story tools with the scripts from the same checkout."""

import base64
from concurrent.futures import ThreadPoolExecutor
from io import BytesIO
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from packages.mcp.tools.features import Context, story
from tools.mcp_tests.support import McpTestCase
from tools.test_package_tools import LAB

ROOT = LAB.parents[2]
VIDEO = ROOT / "tools/video"
PACKAGE = "godot_ssr"
BEAT = "c1-sources"


class StoryTools(McpTestCase):
    def test_concurrent_reports_have_private_vocabularies(self) -> None:
        env = dict(os.environ, RENDER_LAB_ROOT=str(ROOT), RENDER_LAB_BIN=str(LAB))
        with tempfile.TemporaryDirectory() as tmp:
            contexts = [Context(Path(tmp), env) for _ in range(2)]
            with ThreadPoolExecutor(max_workers=2) as pool:
                explain = pool.submit(story.beat_explain, contexts[0], {"package": PACKAGE, "beat": BEAT})
                lint = pool.submit(story.narration_lint, contexts[1], {"package": PACKAGE})
                for future in (explain, lint):
                    result = future.result()
                    self.assertFalse(result["isError"], result["content"][0])
            for suffix in (".lam", ".keys.json"):
                files = [ctx.directory / (PACKAGE + suffix) for ctx in contexts]
                self.assertFalse(files[0].samefile(files[1]))
                self.assertTrue(files[0].stat().st_size)
                self.assertEqual(files[0].read_bytes(), files[1].read_bytes())

    def test_catalog_and_invalid_calls(self) -> None:
        tools = self.tools()
        for name in ("beat_explain", "animation_density", "narration_lint", "beat_preview", "prepared_compare"):
            self.assertIn(name, tools)
        args = {"package": PACKAGE, "beat": BEAT}
        for invalid in ({"video": True}, {"all": True}, {"beat": "../out"}, {"beat": "--video"}):
            self.assertTrue(self.tool("beat_preview", args | invalid)["isError"])
        self.assertTrue(self.tool("narration_lint", {"package": PACKAGE, "lang": "xx"})["isError"])

    def test_failed_beat_keeps_session_available(self) -> None:
        requests = [{"method": "tools/call", "id": i, "params": {"name": "beat_explain",
                     "arguments": {"package": PACKAGE, "beat": beat}}}
                    for i, beat in enumerate(("no-such-beat", BEAT), 1)]
        failed, good = self.exchange(requests)
        self.assertTrue(failed["result"]["isError"])
        self.assertIn("no-such-beat", failed["result"]["content"][0]["text"])
        self.assertFalse(good["result"]["isError"])
        self.assertIn(BEAT, good["result"]["structuredContent"]["stdout"])

    def compare_report(self, tool: str, args: dict[str, str], name: str, *options: str) -> None:
        command = [sys.executable, "-I", "-B", "-X", "utf8", str(VIDEO / name)]
        if "package" in args:
            command.extend(["--binary", str(LAB), "--package", PACKAGE])
        expected = subprocess.run([*command, *options], capture_output=True, timeout=120)
        if name != "compare.py":
            self.assertEqual(expected.returncode, 0, expected.stderr)
        result = self.tool(tool, args)
        self.assertEqual(result["isError"], expected.returncode != 0)
        self.assertEqual(json.loads(result["content"][0]["text"]),
                         {"exitCode": expected.returncode, "stdout": expected.stdout.decode(),
                          "stderr": expected.stderr.decode()})

    def test_story_reports(self) -> None:
        package = {"package": PACKAGE}
        self.compare_report("beat_explain", dict(package, beat=BEAT), "check.py", "--explain", BEAT)
        self.compare_report("animation_density", package, "check.py", "--animations")
        self.compare_report("narration_lint", dict(package, lang="zh-CN"), "lint.py", "--lang", "zh-CN")

    def test_compare_preserves_differences(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            before, after = Path(tmp) / "before", Path(tmp) / "after"
            timeline = ROOT / "packages/godot_ssr_narration/build/timelines/en/timeline.json"
            data = timeline.read_bytes() if timeline.exists() else b'{"frames": 3}'
            for folder in (before, after):
                folder.mkdir()
                (folder / "timeline.json").write_bytes(data)
            args = {"before": str(before), "after": str(after)}
            self.compare_report("prepared_compare", args, "compare.py", str(before), str(after))
            (after / "timeline.json").write_text('{"frames": 4}')
            self.compare_report("prepared_compare", args, "compare.py", str(before), str(after))

    @unittest.skipUnless(os.environ.get("RENDER_LAB_TEST_GPU"), "requires an offscreen GPU")
    def test_preview(self) -> None:
        from tools.video.config import Config, Environment
        if not Environment().python.exists() or not Config.load(PACKAGE, "en").audio_cache.is_dir():
            self.skipTest("requires video environment and cached narration")
        from PIL import Image
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run([sys.executable, VIDEO / "build.py", "--package", PACKAGE, "--binary", LAB,
                            "--preview", BEAT, "--cached-audio-only", "--prepare-dir", tmp],
                           check=True, capture_output=True, timeout=600)
            folder = Path(tmp) / "video/en/preview" / BEAT
            index = json.loads((folder / "index.json").read_bytes())
            result = self.tool("beat_preview", {"package": PACKAGE, "beat": BEAT}, timeout=610)
            self.assertFalse(result["isError"], result["content"][0])
            self.assertEqual(result["structuredContent"]["frames"], index)
            for entry, block in zip(index, result["content"][1:], strict=True):
                with Image.open(folder / entry["file"]) as expected, Image.open(BytesIO(base64.b64decode(block["data"]))) as actual:
                    self.assertEqual(actual.size, expected.size)
                    self.assertEqual(actual.convert("RGBA").tobytes(), expected.convert("RGBA").tobytes())
