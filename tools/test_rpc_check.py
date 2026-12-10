"""The parts of `tools/rpc_check.py` that do not need a GPU, checked where the platform changes them.

    python3 -m unittest tools/test_rpc_check.py

The RPC itself speaks UTF-8, and Windows' locale encoding is not UTF-8; its file names also reject the `?` and `=`
of a snapshot page spec. The Windows-only tests are skipped elsewhere, where those failures cannot happen.
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rpc_check


class SnapshotNames(unittest.TestCase):
    def test_a_page_spec_is_a_file_name_on_every_platform(self) -> None:
        self.assertEqual(rpc_check.snapshot_stem("room"), "room")
        stem = rpc_check.snapshot_stem("room?frame.width=2048.0&name=a b")
        self.assertNotIn("?", stem)
        self.assertNotIn("=", stem)
        self.assertNotIn(" ", stem)


@unittest.skipUnless(sys.platform == "win32", "the locale-encoding bug only occurs on Windows")
class WindowsText(unittest.TestCase):
    def test_swapped_reads_and_writes_utf8(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "en.ftl"
            original = "title = 《…》\n"
            path.write_bytes(original.encode("utf-8"))
            with rpc_check.swapped(path, "title = changed → here\n"):
                self.assertEqual(
                    path.read_text(encoding="utf-8"), "title = changed → here\n"
                )
            self.assertEqual(path.read_bytes(), original.encode("utf-8"))

    def test_the_default_binary_is_the_windows_executable(self) -> None:
        self.assertEqual(rpc_check.DEFAULT_BINARY.name, "render-lab.exe")

    def test_the_client_reads_a_utf8_reply(self) -> None:
        # A stand-in server writes a reply the Windows code page cannot decode, as `describe` does with its `…`.
        with tempfile.TemporaryDirectory() as folder:
            # A non-ASCII path, as `%TEMP%` may have: `cmd.exe` reads the launcher in the console code page,
            # so its text holds no path; the paths ride in the environment, which Windows passes as Unicode.
            root = Path(folder) / "…"
            root.mkdir()
            fake = root / "fake.py"
            fake.write_text(
                "import json\n"
                "import sys\n"
                "out = sys.stdout.buffer\n"
                "for line in sys.stdin.buffer:\n"
                "    request = json.loads(line)\n"
                "    reply = {'jsonrpc': '2.0', 'id': request['id'], 'result': {'note': '…'}}\n"
                "    out.write(json.dumps(reply, ensure_ascii=False).encode('utf-8') + b'\\n')\n"
                "    out.flush()\n",
                encoding="utf-8",
            )
            launcher = root / "fake-render-lab.cmd"
            launcher.write_bytes(
                b'@echo off\r\n"%FAKE_RENDER_LAB_PYTHON%" "%FAKE_RENDER_LAB_SCRIPT%" %*\r\n'
            )
            paths = {
                "FAKE_RENDER_LAB_PYTHON": sys.executable,
                "FAKE_RENDER_LAB_SCRIPT": str(fake),
            }
            with mock.patch.dict(os.environ, paths):
                client = rpc_check.Client(launcher, root, timeout=10)
                try:
                    result = client.request("describe")
                finally:
                    client.close()
        self.assertEqual(result["note"], "…")


if __name__ == "__main__":
    unittest.main()
