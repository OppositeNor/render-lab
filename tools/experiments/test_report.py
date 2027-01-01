"""Tests of the experiment report (report.py): `python3 -m unittest tools/experiments/test_report.py`."""
from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402

import report  # noqa: E402


def stat(mean: float, sd: float = 0.1) -> dict[str, float]:
    return {"mean": mean, "sd": sd, "p95": mean + sd}


def make_results(directory: Path) -> None:
    """A research run's directory as lab/src/research.rs writes it: three swept runs and a variant."""
    (directory / "images").mkdir(parents=True)
    (directory / "flip").mkdir()
    picture = np.zeros((18, 32, 3), dtype=np.float32)
    plt.imsave(directory / "images" / "reference.png", picture)
    runs = []
    for i, (name, varied, flip, gpu) in enumerate([("base", {}, 0.10, 4.0), ("bias=1", {"bias": 1.0}, 0.05, 4.2), ("bias=2", {"bias": 2.0}, 0.08, 3.9), ("off", {"bounces": False}, 0.2, 3.0)]):
        slug = f"{i:02}-{name}"
        plt.imsave(directory / "images" / f"{slug}.png", picture + i * 0.1)
        plt.imsave(directory / "flip" / f"{slug}.png", picture)
        runs.append({
            "name": name,
            "image": f"images/{slug}.png",
            "flip": f"flip/{slug}.png",
            "varied": varied,
            "values": varied,
            "samples": [],
            "summary": {"flip": stat(flip, 0.01), "psnr": stat(30.0 + i), "gpu_ms": stat(gpu), "gpu:scene pass": stat(gpu * 0.6), "gpu:composite": stat(gpu * 0.4)},
        })
    (directory / "results.json").write_text(json.dumps({
        "experiment": "test", "description": "A test.", "investigation": "x/y", "reference": "images/reference.png",
        "varied": ["bias", "bounces"], "metrics": ["gpu_ms", "psnr", "flip"], "passes": ["scene pass", "composite"], "runs": runs,
    }))
    (directory / "manifest.json").write_text(json.dumps({"describe": "abc123-dirty", "gpu": {"name": "Test GPU", "backend": "Vulkan"}, "resolution": [32, 18], "frames": 4, "warmup": 2, "repeats": 3, "timestamps": True, "sha256": "00"}))
    (directory / "convergence.csv").write_text("run,frame,psnr,flip\nbase,1,20,0.3\nbase,2,25,0.2\nbias=1,1,21,0.25\nbias=1,2,27,0.1\n")


class Report(unittest.TestCase):
    def test_writes_every_part(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            make_results(directory)
            page = report.report(directory)
            out = directory / "report"
            for name in ("summary.md", "sweep-bias.png", "pareto.png", "passes.png", "convergence.png", "grid.png", "report.html"):
                self.assertTrue((out / name).exists(), name)
            summary = (out / "summary.md").read_text(encoding="utf-8")
            self.assertIn("| run | bias | bounces | GPU time (ms) | PSNR (dB) | ꟻLIP |", summary)
            self.assertIn("abc123-dirty", summary)
            # The lowest ꟻLIP and the highest PSNR are the best.
            self.assertIn("Best ꟻLIP: **bias=1**", summary)
            self.assertIn("Best PSNR (dB): **off**", summary)
            self.assertIn("<table>", page.read_text(encoding="utf-8"))

    def test_numbers(self) -> None:
        self.assertEqual(report.number(True), 1.0)
        self.assertIsNone(report.number("128"))
        self.assertEqual(report.fmt(999.0), "∞")
        self.assertEqual(report.fmt(0.00012), "1.20e-04")

    def test_convergence_without_image_metrics_keeps_tables(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            results = {
                "experiment": "timing", "description": "", "investigation": "x/y", "reference": None,
                "varied": [], "metrics": ["cpu_ms"], "passes": [],
                "runs": [{"name": "base", "image": None, "flip": None, "varied": {}, "values": {},
                          "samples": [], "summary": {"cpu_ms": stat(1.0)}}],
            }
            (directory / "results.json").write_text(json.dumps(results), encoding="utf-8")
            (directory / "manifest.json").write_text("{}", encoding="utf-8")
            (directory / "convergence.csv").write_text("run,frame\nbase,1\n", encoding="utf-8")
            out = directory / "report"
            stdout = io.StringIO()
            with contextlib.redirect_stdout(stdout):
                self.assertEqual(report.main([str(directory), "--out", str(out), "--json"]), 0)
            payload = json.loads(stdout.getvalue())
            self.assertEqual(payload["experiment"], "timing")
            self.assertEqual([run["name"] for run in payload["runs"]], ["base"])
            self.assertEqual(payload["images"], [])

    def test_json_tables_and_cli(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            make_results(directory)
            built = report.build_report(directory)
            self.assertEqual(built["experiment"], "test")
            runs = {run["name"]: run for run in built["runs"]}
            self.assertEqual(runs["bias=1"]["varied"], {"bias": 1.0})
            self.assertAlmostEqual(runs["bias=1"]["summary"]["flip"]["mean"], 0.05)
            self.assertAlmostEqual(runs["bias=1"]["summary"]["flip"]["p95"], 0.06)
            best = {row["metric"]: row for row in built["best"]}
            self.assertEqual((best["flip"]["run"], best["flip"]["lower_is_better"]), ("bias=1", True))
            self.assertEqual(best["psnr"]["run"], "off")
            images = [Path(name) for name in built["images"]]
            self.assertTrue(any(path.name == "grid.png" for path in images))
            self.assertTrue(all(path.is_file() for path in images))

            out = directory / "json-report"
            stdout = io.StringIO()
            with contextlib.redirect_stdout(stdout):
                self.assertEqual(report.main([str(directory), "--out", str(out), "--json"]), 0)
            payload = json.loads(stdout.getvalue())
            self.assertEqual(payload["experiment"], "test")
            self.assertEqual(len(payload["runs"]), 4)
            self.assertEqual(payload["best"][0]["metric"], "gpu_ms")
            self.assertTrue((out / "report.html").is_file())
            self.assertTrue(all(Path(name).is_file() for name in payload["images"]))


if __name__ == "__main__":
    unittest.main()
