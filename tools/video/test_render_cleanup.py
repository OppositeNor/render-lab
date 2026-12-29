"""The video builder must reap every range before releasing the GPU."""

from pathlib import Path
import subprocess
import sys
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import outputs  # noqa: E402


class RenderCleanup(unittest.TestCase):
    def test_interrupted_launch_reaps_prior_ranges(self) -> None:
        cfg = mock.Mock()
        cfg.build.return_value = Path("unused")
        cfg.timeline.return_value.read_text.return_value = '{"totalFrames":900}'
        for failure in (OSError, KeyboardInterrupt):
            children = [mock.Mock(), mock.Mock()]
            for child in children:
                child.poll.return_value = None
                child.returncode = None
            with self.subTest(failure=failure), mock.patch.object(outputs, "lab", return_value=[]), \
                    mock.patch.object(subprocess, "Popen", side_effect=[*children, failure()]):
                with self.assertRaises(failure):
                    outputs.render_video(cfg, mock.Mock(), Path("lab"), None, (640, 360), jobs=3, encoder="x264")
                for child in children:
                    child.kill.assert_called_once()
                    child.wait.assert_called_once()
                    child.stdout.close.assert_called_once()
