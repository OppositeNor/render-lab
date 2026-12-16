"""Tests of the frame identity check (frame_identity.py): `python3 -m unittest tools/test_frame_identity.py`."""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from unittest import mock
import tempfile
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from frame_identity import (  # noqa: E402
    MARKER,
    Options,
    Still,
    draw,
    duplicates,
    environment,
    left_out,
    outside,
    prepare,
    Result,
    beat_midpoints,
    bounding_box,
    compare,
    difference_image,
    failed,
    homes,
    ignored,
    listed_packages,
    noise_mask,
    parse_ignore,
    parse_size,
    pixel_hash,
    report_markdown,
    seen_packages,
    timeline_stills,
    union,
    write_whole,
)


def image(width: int = 40, height: int = 30, value: int = 10) -> np.ndarray:
    """A flat RGBA image."""
    return np.full((height, width, 4), value, dtype=np.uint8)


class Masking(unittest.TestCase):
    def test_an_empty_mask_has_no_box(self) -> None:
        self.assertIsNone(bounding_box(np.zeros((4, 4), dtype=bool)))

    def test_noise_is_where_the_base_disagrees_with_itself(self) -> None:
        first, second = image(), image()
        second[5, 7, 1] = 11
        noise = noise_mask([first, second], 1)
        self.assertEqual(bounding_box(noise), (6, 4, 9, 7))
        self.assertEqual(int(noise.sum()), 9)

    def test_far_spots_of_noise_get_a_box_each(self) -> None:
        first, second, third = image(), image(), image()
        second[2, 3] = 0
        third[20, 30] = 0
        noise = noise_mask([first, second, third], 2)
        self.assertEqual(int(noise.sum()), 25 + 25)
        self.assertFalse(noise[10, 10])
        self.assertTrue(noise[2, 3] and noise[20, 30])

    def test_near_spots_of_noise_share_a_box(self) -> None:
        first, second = image(60, 60), image(60, 60)
        second[10, 10] = 0
        second[10, 14] = 0
        second[40, 50] = 0
        noise = noise_mask([first, second], 4)
        self.assertTrue(noise[10, 12])
        self.assertEqual(bounding_box(noise[:30]), (6, 6, 19, 15))
        self.assertEqual(bounding_box(noise[30:]), (46, 6, 55, 15))

    def test_noise_over_most_of_the_frame_is_unverified(self) -> None:
        base1, base2, head = image(), image(), image()
        base2[:, :] = 50
        head[15, 20] = 60
        result = compare("a", [base1, base2], [head], noise_mask([base1, base2], 4))
        self.assertEqual(result.status, "unverified")
        self.assertIn("100%", result.note)

    def test_a_head_rerender_of_another_size_is_named(self) -> None:
        result = compare("a", [image(40, 30)], [image(40, 30, 9), image(20, 10)], np.zeros((30, 40), dtype=bool))
        self.assertEqual((result.status, result.note), ("differs", "size 20x10, base 40x30"))

    def test_one_base_render_has_no_noise(self) -> None:
        self.assertFalse(noise_mask([image()], 16).any())


class Comparison(unittest.TestCase):
    def test_the_hash_ignores_the_encoding_but_not_the_size(self) -> None:
        self.assertEqual(pixel_hash(image()), pixel_hash(image().copy()))
        self.assertNotEqual(pixel_hash(image(40, 30, 0)), pixel_hash(image(30, 40, 0)))

    def test_identical_stills_match(self) -> None:
        self.assertEqual(compare("a", [image()], [image()], noise_mask([image()], 16)).status, "match")

    def test_a_head_render_equal_to_a_base_render_is_noise(self) -> None:
        base1, base2, head1 = image(), image(), image()
        base2[0, 0, 0] = 99
        head1[0, 0, 0] = 98
        result = compare("a", [base1, base2], [head1, base2.copy()], noise_mask([base1, base2], 16))
        self.assertEqual(result.status, "noise")

    def test_a_difference_inside_the_noise_is_noise(self) -> None:
        base1, base2, head = image(), image(), image()
        base2[10, 10] = 50
        head[12, 14] = 60
        result = compare("a", [base1, base2], [head], noise_mask([base1, base2], 4))
        self.assertEqual(result.status, "noise")
        self.assertEqual(result.noise, 81)

    def test_a_difference_outside_the_noise_differs(self) -> None:
        base1, base2, head = image(), image(), image()
        base2[2, 2] = 50
        head[20, 30:33] = 60
        result = compare("a", [base1, base2], [head], noise_mask([base1, base2], 4))
        self.assertEqual(result.status, "differs")
        self.assertEqual(result.pixels, 3)
        self.assertEqual(result.box, (30, 20, 33, 21))

    def test_a_pixel_must_differ_in_every_head_render(self) -> None:
        base, head1, head2 = image(), image(), image()
        head1[20, 30] = 60
        head1[5, 5] = 60
        head2[5, 5] = 60
        result = compare("a", [base], [head1, head2], noise_mask([base], 0))
        self.assertEqual((result.pixels, result.box), (1, (5, 5, 6, 6)))

    def test_an_ignored_box_is_noise(self) -> None:
        base, head = image(), image()
        head[5, 5] = 60
        ignore = [parse_ignore("demo/x/@4,4,8,8")]
        self.assertEqual(ignore, [("demo/x/", (4, 4, 8, 8))])
        noise = ignored("demo/x/room", base.shape, ignore)
        self.assertEqual(int(noise.sum()), 16)
        self.assertEqual(compare("demo/x/room", [base], [head], noise).status, "noise")
        self.assertFalse(ignored("demo/y/room", base.shape, ignore).any())

    def test_a_different_size_differs(self) -> None:
        result = compare("a", [image(40, 30)], [image(30, 40)], noise_mask([image(40, 30)], 16))
        self.assertEqual(result.status, "differs")
        self.assertIn("size 30x40", result.note)

    def test_the_difference_image_marks_changes_red_and_noise_blue(self) -> None:
        base, head = image(), image()
        head[1, 1] = 200
        noise = np.zeros((30, 40), dtype=bool)
        noise[20, 20] = True
        out = difference_image(base, head, noise)
        self.assertEqual(out.shape, (30, 40, 3))
        self.assertEqual(tuple(out[1, 1]), (255, 0, 0))
        self.assertGreater(out[20, 20, 2], out[20, 20, 0])


class Report(unittest.TestCase):
    RESULTS = [
        Result("page/title", "match"),
        Result("demo/x/room", "differs", pixels=12, box=(1, 2, 3, 4), noise=5),
        Result("page/viewer", "noise", noise=40),
        Result("demo/x/new", "new", note="base: no demonstration `new`"),
    ]

    def test_the_table_lists_what_does_not_match_worst_first(self) -> None:
        text = report_markdown(self.RESULTS, False, 90.0)
        self.assertIn("4 stills in 1.5 min: 1 differs, 1 new, 1 noise, 1 match.", text)
        rows = [line for line in text.splitlines() if line.startswith("| `")]
        self.assertEqual([row.split("`")[1] for row in rows], ["demo/x/room", "demo/x/new", "page/viewer"])
        self.assertIn("| 12 | 1, 2, 3, 4 | 5 |", rows[0])

    def test_a_difference_fails_unless_frames_are_meant_to_change(self) -> None:
        self.assertTrue(failed(self.RESULTS, False))
        self.assertFalse(failed(self.RESULTS, True))
        self.assertIn("Frames: changed", report_markdown(self.RESULTS, True, 1.0))
        self.assertFalse(failed([r for r in self.RESULTS if r.status != "differs"], False))

    def test_a_head_that_cannot_draw_fails(self) -> None:
        self.assertTrue(failed([Result("page/a", "head-failed"), Result("page/b", "match")], False))
        self.assertFalse(failed([Result("page/a", "failed"), Result("page/b", "match")], False))

    def test_nothing_compared_fails_even_with_frames_changed(self) -> None:
        for results in ([Result("page/a", "failed"), Result("page/b", "new")], []):
            self.assertTrue(failed(results, False))
            self.assertTrue(failed(results, True))
        self.assertIn("No still was compared", report_markdown([Result("page/a", "failed")], False, 1.0))

    def test_a_report_only_difference_does_not_fail(self) -> None:
        results = [Result("demo/x/room", "differs", pixels=1, report_only=True)]
        self.assertFalse(failed(results, False))
        self.assertIn("(report only)", report_markdown(results, False, 1.0))


class Inputs(unittest.TestCase):
    def test_an_ignore_needs_a_prefix_and_a_box(self) -> None:
        for bad in ("1180,222,1270,246", "@1,2,3,4", "demo/x@-10,0,5,5", "demo/x@5,0,4,5", "demo/x@1,2,3"):
            with self.assertRaises(argparse.ArgumentTypeError, msg=bad):
                parse_ignore(bad)

    def test_a_listing_gives_its_packages(self) -> None:
        listing = "godot_ssr   godot/ssr   SSR (Godot Engine)\n\nfoo   x/y   Foo\n"
        self.assertEqual(listed_packages(listing), ["godot_ssr", "foo"])
        self.assertEqual(listed_packages("no investigation is installed\n"), [])

    def test_sizes(self) -> None:
        self.assertEqual(parse_size("720p"), (1280, 720))
        self.assertEqual(parse_size("640x360"), (640, 360))

    def test_a_timeline_gives_its_beat_midpoints_and_its_package(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "packages/foo_narration/build/timelines/en/timeline.json"
            path.parent.mkdir(parents=True)
            beats = [{"startFrame": 0, "frames": 100}, {"startFrame": 100, "frames": 51}]
            path.write_text(json.dumps({"beats": beats}))
            self.assertEqual(beat_midpoints(path), [50, 125])
            stills = timeline_stills(str(path))
            self.assertEqual([s.id for s in stills], ["timeline/foo/en/frame-000050", "timeline/foo/en/frame-000125"])
            self.assertEqual(stills[0].package, "foo")
            self.assertEqual(timeline_stills(f"bar={path}")[0].package, "bar")
            odd = Path(root) / "run=2/packages/baz_narration/build/timelines/en/timeline.json"
            odd.parent.mkdir(parents=True)
            odd.write_text(json.dumps({"beats": beats}))
            self.assertEqual(timeline_stills(str(odd))[0].package, "baz")
            self.assertEqual(timeline_stills(f"qux={odd}")[0].timeline, odd.resolve())


def checkout(root: Path, name: str, published: list[str], local: list[str]) -> Path:
    """A git checkout with a manifest per package: `published` tracked, `local` ignored (`.git/info/exclude`)."""
    path = root / name
    for package in [*published, *local]:
        (path / "packages" / package).mkdir(parents=True)
        (path / "packages" / package / "manifest.toml").write_text("")
    subprocess.run(["git", "init", "-q", str(path)], check=True)
    (path / ".git/info/exclude").write_text("".join(f"packages/{p}/\n" for p in local))
    subprocess.run(["git", "-C", str(path), "add", "packages"], check=True)
    return path


class Packages(unittest.TestCase):
    def test_a_local_package_only_the_head_holds_is_left_out(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            base = checkout(Path(root), "base", ["render_lab", "a"], [])
            head = checkout(Path(root), "head", ["render_lab", "a", "new"], ["local"])
            self.assertEqual(seen_packages(base, head), "a,render_lab")
            # A package the change adds is published, so the head sees it; the local one is left out.
            self.assertEqual(seen_packages(head, base), "a,new,render_lab")
            self.assertEqual(left_out(head, seen_packages(head, base)), ["local"])

    def test_a_local_package_both_checkouts_hold_is_compared(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            base = checkout(Path(root), "base", ["render_lab"], ["local"])
            head = checkout(Path(root), "head", ["render_lab"], ["local"])
            self.assertEqual(seen_packages(base, head), "local,render_lab")
            self.assertEqual(seen_packages(head, base), "local,render_lab")

    def test_a_binary_outside_a_checkout_sees_every_package(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            head = checkout(Path(root), "head", ["render_lab"], ["local"])
            self.assertIsNone(seen_packages(None, head))
            self.assertEqual(seen_packages(head, None), "render_lab")
            self.assertEqual(left_out(None, None), [])

    def test_the_environment_names_only_the_packages_given(self) -> None:
        with mock.patch.dict("os.environ", {"RENDER_LAB_ONLY_PACKAGES": "x", "RENDER_LAB_ROOT": "/r"}):
            self.assertNotIn("RENDER_LAB_ONLY_PACKAGES", environment())
            self.assertNotIn("RENDER_LAB_ROOT", environment("a"))
            self.assertEqual(environment("a,b")["RENDER_LAB_ONLY_PACKAGES"], "a,b")


class Output(unittest.TestCase):
    def test_an_earlier_output_is_emptied(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            out = Path(root) / "out"
            prepare(out, [])
            (out / "old.png").write_bytes(b"")
            prepare(out, [])
            self.assertEqual(sorted(p.name for p in out.iterdir()), [MARKER])

    def test_a_directory_the_tool_does_not_own_is_kept(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            (Path(root) / "source.rs").write_text("fn main() {}")
            with self.assertRaises(SystemExit):
                prepare(Path(root), [])
            self.assertTrue((Path(root) / "source.rs").is_file())

    def test_a_directory_that_holds_a_binary_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(SystemExit):
                prepare(Path(root), [Path(root) / "target/release/render-lab"])

    def test_a_directory_inside_a_binarys_directory_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            release = Path(root) / "target/release"
            with self.assertRaises(SystemExit):
                prepare(release / "packages/foo", [], (release,))
            with self.assertRaises(SystemExit):
                prepare(release, [], (release,))
            prepare(Path(root) / "out", [], (release,))

    def test_a_checkouts_package_sources_are_a_home(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            checkout = Path(root)
            (checkout / "Cargo.toml").write_text("")
            (checkout / "packages").mkdir()
            binary = checkout / "target/release/render-lab"
            self.assertEqual(homes(binary), (binary.parent, checkout / "packages"))
            with self.assertRaises(SystemExit):
                prepare(checkout / "packages/out", [], homes(binary))
            self.assertEqual(homes(Path(root) / "elsewhere/render-lab"), (Path(root) / "elsewhere",))

    def test_a_report_is_written_whole(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "report.md"
            write_whole(path, "text")
            self.assertEqual(path.read_text(), "text")
            self.assertEqual([p.name for p in Path(root).iterdir()], ["report.md"])

    def test_a_directory_that_holds_a_timeline_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as root:
            out = Path(root) / "out"
            prepare(out, [])
            with self.assertRaises(SystemExit):
                prepare(out, [out / "timelines/en/timeline.json"])
            self.assertTrue((out / MARKER).is_file())

    def test_the_union_keeps_the_first_order(self) -> None:
        self.assertEqual(union(["room", "bounds"], ["room", "cells", "bounds"]), ["room", "bounds", "cells"])

    def test_stills_with_one_id_are_found(self) -> None:
        stills = [Still("timeline/foo/en/frame-000050"), Still("page/title"), Still("timeline/foo/en/frame-000050")]
        self.assertEqual(duplicates(stills), ["timeline/foo/en/frame-000050"])

    def test_ids_that_leave_the_output_are_found(self) -> None:
        stills = [Still("demo/x/room"), Still("demo/x/../../etc"), Still("/abs"), Still("demo//room"),
                  Still("demo/x/..\\..\\etc"), Still("demo/C:/room")]
        self.assertEqual([s.id for s in stills if s.id in outside(stills)], [s.id for s in stills[1:]])

    def test_a_batch_holds_frames_of_one_timeline_and_package(self) -> None:
        path = Path("/a/en/timeline.json")
        stills = [Still("a", package="foo", timeline=path, frame=1), Still("b", package="foo", timeline=path, frame=2),
                  Still("c", package="bar", timeline=path, frame=1)]
        batches: list[list[str]] = []

        def fake(options: Options, binary: Path, batch: list[Still], pngs: list[Path]) -> list[str | None]:
            batches.append([s.id for s in batch])
            return [None for _ in batch]

        options = Options(Path("b"), Path("h"), Path("/out"), (64, 64), 2, 16, 1.0)
        with mock.patch("frame_identity.draw_frames", fake):
            draw(options, Path("b"), stills, "base")
        self.assertEqual(batches, [["a", "b"], ["c"]])


if __name__ == "__main__":
    unittest.main()
