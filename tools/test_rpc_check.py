"""The parts of `tools/rpc_check.py` that do not need a GPU, checked where the platform changes them.

    python3 -m unittest tools/test_rpc_check.py

The RPC itself speaks UTF-8, and Windows' locale encoding is not UTF-8; its file names also reject the `?` and `=`
of a snapshot page spec. The Windows-only tests are skipped elsewhere, where those failures cannot happen.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rpc_check


class InspectorViewport(unittest.TestCase):
    def test_unstable_viewport_is_reported_as_skipped(self) -> None:
        investigation = {"package": "moving", "path": "here", "demos": ["demo"]}
        for package in ("moving", None):
            with self.subTest(package=package), mock.patch("builtins.print") as output:
                client = mock.Mock(skipped=0)
                client.request.return_value = []
                with mock.patch.object(rpc_check, "check_read_leaves_the_window", return_value=False):
                    rpc_check.check_inspector_viewport(client, "node.image", investigation, package)
                self.assertEqual(client.skipped, 1)
                self.assertTrue(output.call_args.args[0].startswith("SKIP"))
                if package:
                    client.request.assert_not_called()
                else:
                    client.request.assert_any_call("investigations")

    def test_stable_fallback_completes_the_comparison(self) -> None:
        investigation = {"package": "moving", "path": "here", "demos": ["demo"]}
        client = mock.Mock(skipped=0)
        client.request.return_value = [dict(investigation, package="still", available=True)]
        with (
            mock.patch.object(rpc_check, "check_read_leaves_the_window", side_effect=[False, True]),
            mock.patch.object(rpc_check, "inspect_a_resource", return_value="node.other"),
        ):
            rpc_check.check_inspector_viewport(client, "node.image", investigation, None)
        self.assertEqual(client.skipped, 0)
        client.request.assert_called_with("open", {"package": "moving:here", "demo": "demo"})


class SnapshotNames(unittest.TestCase):
    def test_a_page_spec_is_a_file_name_on_every_platform(self) -> None:
        self.assertEqual(rpc_check.snapshot_stem("room"), "room")
        stem = rpc_check.snapshot_stem("room?frame.width=2048.0&name=a b")
        self.assertNotIn("?", stem)
        self.assertNotIn("=", stem)
        self.assertNotIn(" ", stem)


class Discovery(unittest.TestCase):
    def test_the_runtime_folder_follows_the_lab(self) -> None:
        home = "/home/a"
        self.assertEqual(
            rpc_check.runtime_dir({"XDG_RUNTIME_DIR": "/run/user/1000", "HOME": home}, "linux", 1000),
            Path("/run/user/1000/render-lab"),
        )
        self.assertEqual(
            rpc_check.runtime_dir({"HOME": home}, "linux", 1000), Path(home) / ".cache" / "render-lab" / "run"
        )
        self.assertEqual(
            rpc_check.runtime_dir({"XDG_CACHE_HOME": "/c", "HOME": home}, "linux", 1000),
            Path("/c/render-lab/run"),
        )
        self.assertEqual(
            rpc_check.runtime_dir({"TMPDIR": "/var/folders/x/T", "HOME": home}, "darwin", 501),
            Path("/var/folders/x/T/render-lab-501"),
        )
        # A relative folder is not used.
        self.assertEqual(rpc_check.runtime_dir({"XDG_RUNTIME_DIR": "run", "HOME": home}, "linux", 1), Path(home) / ".cache" / "render-lab" / "run")
        self.assertIsNone(rpc_check.runtime_dir({}, "linux", 1))
        self.assertEqual(
            rpc_check.runtime_dir({"LOCALAPPDATA": r"C:\Users\a\AppData\Local"}, "win32", None),
            Path(r"C:\Users\a\AppData\Local") / "render-lab" / "run",
        )
        # Without `LOCALAPPDATA`: the profile's local folder, never a temporary one.
        self.assertEqual(
            rpc_check.runtime_dir({"USERPROFILE": r"C:\Users\a", "TEMP": r"C:\T"}, "win32", None),
            Path(r"C:\Users\a") / "AppData" / "Local" / "render-lab" / "run",
        )
        self.assertIsNone(rpc_check.runtime_dir({"TEMP": r"C:\T"}, "win32", None))
        self.assertIsNone(rpc_check.runtime_dir({}, "win32", None))

    def test_a_discovery_file_names_its_process_and_endpoint(self) -> None:
        entry = {
            "pid": 42,
            "endpoint": r"\\.\pipe\render-lab-S-1-5-21-1-42",
            "host": "headless",
            "version": "0.1.0",
            "protocol": "jsonrpc-2.0",
            "root": "/lab",
            "started": 1,
        }
        text = json.dumps(entry)
        self.assertEqual(rpc_check.parse_discovery(text, 42), entry)
        with self.assertRaises(ValueError):
            rpc_check.parse_discovery(text, 43)
        with self.assertRaises(ValueError):
            rpc_check.parse_discovery(json.dumps({k: v for k, v in entry.items() if k != "endpoint"}), 42)
        with self.assertRaises(ValueError):
            rpc_check.parse_discovery(json.dumps(dict(entry, protocol="other")), 42)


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
