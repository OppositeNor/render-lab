"""The frame identity check: two builds of the lab draw the same stills, compared by their decoded pixels.

    python3 tools/frame_identity.py --base <base>/target/release/render-lab --head target/release/render-lab --out <dir>

The base binary is a build of the change's parent commit (a `git worktree` of it, built beside the checkout; AGENTS.md,
"Validation"), the head binary a build of the change. Each draws the same stills offscreen, one process per still:

- `--pages`: the homepage's pages and the viewer's (`home --snapshot … --page <page>`; `--page` names others), with
  the investigation `--page-package` names (default: the base's first, given to both binaries);
- `--demos`: every demonstration of every package that holds an investigation (`home --snapshot … --page
  viewer:<demo>`), or of the packages `--package` names;
- `--timeline [PACKAGE=]PATH`: a built timeline's beat midpoints (`render --timeline … --snapshot …`, eight a batch).

Without any of them it draws the pages and the demonstrations. Two stills match when their decoded RGBA pixels hash
the same. A still that differs is drawn again alone with both binaries (the base `--repeat-base` times in all). The box
that holds every pixel where the base disagrees with itself, padded by `--pad` pixels, is its noise and left out, as
the manual check masked it (a few renders do not find every pixel a noisy viewport can change), with the boxes of known
noise `--ignore` names (a measured time on screen); the still differs only if the head differs from the base outside
them, in both of its renders.

Each binary sees only the packages both builds can (`RENDER_LAB_ONLY_PACKAGES`): those its checkout publishes (what
`git ls-files --cached --others --exclude-standard` lists), and those both checkouts hold. A local package (ignored)
that only one checkout holds is left out of both, so the pages that list the packages compare; copy its sources into
the baseline to compare it too. A binary outside a checkout sees every package beside it.

The output directory holds `base/` and `head/` (with `--prune`, only the stills that do not match), `diff/` (the head
dimmed, its differing pixels red, the noise blue), `report.json`, and `report.md` (a table for a CI job's summary). The
tool empties it first only if it is empty or an earlier output (its `.frame-identity` marker). The exit status is 1
when a still differs or the head fails to draw one the base draws, unless `--frames-changed` says the change means to
change frames (a commit's `Frames: changed` trailer); the stills of a package `--report-only` names are reported,
never failed. It is 1 too when no still was compared at all (both binaries failed every one, or none was chosen).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
from collections import Counter
from dataclasses import asdict, dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image

# The homepage's pages and the viewer's that draw the same frame every run. Left out: `config` (it prints the themes
# path of the checkout), `select` (it prints the checkout's path to a narration's timeline not built yet),
# `viewer-performance` (measured GPU times), `viewer-graph` (its inspector opens on the pass measured costliest),
# `loading` and `starting` (they show how far a loading thread got when the page is drawn), the pages that need a
# built timeline (`viewer-timeline`, `viewer-diagram`, `viewer-sources`, `select-download`), and those that need
# arguments. The pages in TIMED_PAGES are drawn but reported only.
DEFAULT_PAGES: tuple[str, ...] = (
    "title",
    "fields",
    "packages",
    "select-knowledge",
    "viewer",
    "viewer-dag",
    "viewer-resources",
    "viewer-prerequisites",
    "viewer-knowledge",
    "viewer-knowledge-graph",
    "viewer-experiments",
    "viewer-compare",
    "viewer-animation",
    "viewer-layout",
    "viewer-camera",
    "viewer-scene",
    "viewer-free",
    "viewer-help",
)
# The default pages that also print measured times (the DAG's cards, the Experiments tab's Performance group): drawn so
# their layout is seen, but reported only, since the numbers differ from run to run.
TIMED_PAGES: tuple[str, ...] = ("viewer-dag", "viewer-experiments", "viewer-compare")
TIMELINE_BATCH = 8
MARKER = ".frame-identity"
NONE_INSTALLED = "no investigation is installed"
STATUSES = ("differs", "head-failed", "failed", "new", "unverified", "noise", "match")
# A still whose noise covers more than this share of the frame is unverified, not noise: too little of it was compared.
MAX_NOISE = 0.5
COMPARED = ("differs", "unverified", "noise", "match")


@dataclass
class Still:
    """One still both binaries draw: its id (a path under base/, head/, diff/) and how it is drawn."""

    id: str
    page: str | None = None
    package: str | None = None
    timeline: Path | None = None
    frame: int | None = None


@dataclass
class Result:
    """What the comparison of one still found."""

    id: str
    status: str
    pixels: int = 0
    box: tuple[int, int, int, int] | None = None
    noise: int = 0
    note: str = ""
    report_only: bool = False


@dataclass
class Options:
    """What the command line chose: the binaries, where the stills go, and how they are drawn and compared."""

    base: Path
    head: Path
    out: Path
    size: tuple[int, int]
    repeat_base: int
    pad: int
    timeout: float
    ignore: list[tuple[str, tuple[int, int, int, int]]] = field(default_factory=list)
    log: list[str] = field(default_factory=list)
    # Each binary's packages (`RENDER_LAB_ONLY_PACKAGES`), by its path; a binary without an entry sees all of its own.
    packages: dict[Path, str] = field(default_factory=dict)


def decode(png: Path) -> np.ndarray:
    """A PNG's pixels as an RGBA array (height, width, 4)."""
    with Image.open(png) as image:
        return np.asarray(image.convert("RGBA"))


def pixel_hash(pixels: np.ndarray) -> str:
    """The SHA-256 of an image's size and decoded pixels, which a PNG's encoding does not change."""
    digest = hashlib.sha256(f"{pixels.shape}".encode())
    digest.update(np.ascontiguousarray(pixels).tobytes())
    return digest.hexdigest()


def differing(a: np.ndarray, b: np.ndarray) -> np.ndarray:
    """The pixels where any channel of two images of one size differs, as a (height, width) mask."""
    return np.any(a != b, axis=2)


def bounding_box(mask: np.ndarray) -> tuple[int, int, int, int] | None:
    """The smallest box (x0, y0, x1, y1, exclusive ends) that holds every pixel of the mask, or None if it is empty."""
    ys, xs = np.nonzero(mask)
    if len(xs) == 0:
        return None
    return (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1)


def regions(cells: np.ndarray) -> list[np.ndarray]:
    """The connected regions of a grid's set cells (4-neighbours), each as a mask of the grid."""
    seen = np.zeros_like(cells)
    found = []
    for start in zip(*np.nonzero(cells)):
        if seen[start]:
            continue
        region = np.zeros_like(cells)
        stack = [start]
        seen[start] = True
        while stack:
            # Each cell of the region adds its set neighbours not yet seen.
            y, x = stack.pop()
            region[y, x] = True
            for ny, nx in ((y - 1, x), (y + 1, x), (y, x - 1), (y, x + 1)):
                if 0 <= ny < cells.shape[0] and 0 <= nx < cells.shape[1] and cells[ny, nx] and not seen[ny, nx]:
                    seen[ny, nx] = True
                    stack.append((ny, nx))
        found.append(region)
    return found


def noise_mask(bases: list[np.ndarray], pad: int) -> np.ndarray:
    """The boxes around the places where the base's renders of one still disagree, each padded by `pad` each way.

    Boxes, not the pixels themselves: a few renders do not find every pixel a noisy viewport can change. One box per
    region (disagreeing pixels within about `pad` of each other), so two noisy spots far apart do not mask the frame
    between them.
    """
    disagree = np.zeros(bases[0].shape[:2], dtype=bool)
    for other in bases[1:]:
        disagree |= differing(bases[0], other)
    noise = np.zeros_like(disagree)
    if not disagree.any():
        return noise
    # The pixels gather into cells of `pad` pixels; a cell's neighbours join its region, so near spots merge.
    cell = max(pad, 1)
    height, width = disagree.shape
    rows, cols = -(-height // cell), -(-width // cell)
    padded = np.zeros((rows * cell, cols * cell), dtype=bool)
    padded[:height, :width] = disagree
    cells = padded.reshape(rows, cell, cols, cell).any(axis=(1, 3))
    grown = cells.copy()
    grown[1:] |= cells[:-1]
    grown[:-1] |= cells[1:]
    grown[:, 1:] |= cells[:, :-1]
    grown[:, :-1] |= cells[:, 1:]
    for region in regions(grown):
        pixels = np.kron(region, np.ones((cell, cell), dtype=bool))[:height, :width] & disagree
        box = bounding_box(pixels)
        if box is not None:
            x0, y0, x1, y1 = box
            noise[max(y0 - pad, 0) : y1 + pad, max(x0 - pad, 0) : x1 + pad] = True
    return noise


def ignored(still_id: str, shape: tuple[int, ...], ignore: list[tuple[str, tuple[int, int, int, int]]]) -> np.ndarray:
    """The boxes `--ignore` names for a still (those whose prefix starts its id), as a mask of its size."""
    mask = np.zeros(shape[:2], dtype=bool)
    for prefix, (x0, y0, x1, y1) in ignore:
        if still_id.startswith(prefix):
            mask[y0:y1, x0:x1] = True
    return mask


def compare(still_id: str, bases: list[np.ndarray], heads: list[np.ndarray], noise: np.ndarray) -> Result:
    """Compare a still's head renders with its base renders, outside the noise (a mask of the pixels left out).

    A pixel differs when it differs from the first base render in every head render; the still differs when such a
    pixel lies outside the noise, and is unverified when none does but the noise covers more than MAX_NOISE of the
    frame. The result's `noise` counts the pixels the noise mask leaves out.
    """
    if (odd := next((h for h in heads if h.shape != bases[0].shape), None)) is not None:
        note = f"size {odd.shape[1]}x{odd.shape[0]}, base {bases[0].shape[1]}x{bases[0].shape[0]}"
        return Result(still_id, "differs", note=note)
    if pixel_hash(heads[0]) == pixel_hash(bases[0]):
        return Result(still_id, "match")
    if any(pixel_hash(h) == pixel_hash(b) for h in heads for b in bases):
        return Result(still_id, "noise")
    changed = np.ones(bases[0].shape[:2], dtype=bool)
    for head in heads:
        changed &= differing(bases[0], head)
    outside = changed & ~noise
    if not outside.any() and noise.mean() > MAX_NOISE:
        note = f"the noise covers {noise.mean():.0%} of the frame"
        return Result(still_id, "unverified", noise=int(noise.sum()), note=note)
    if not outside.any():
        return Result(still_id, "noise", noise=int(noise.sum()))
    return Result(still_id, "differs", pixels=int(outside.sum()), box=bounding_box(outside), noise=int(noise.sum()))


def difference_image(base: np.ndarray, head: np.ndarray, noise: np.ndarray) -> np.ndarray:
    """The head dimmed to grey, the base's noise tinted blue, and the pixels that differ outside it red."""
    grey = (head[..., :3].astype(np.float32) @ np.array([0.299, 0.587, 0.114], dtype=np.float32)) * 0.35
    out = np.repeat(grey[..., None], 3, axis=2)
    out[noise] = out[noise] * 0.5 + np.array([0, 0, 160], dtype=np.float32)
    out[differing(base, head) & ~noise] = (255, 0, 0)
    return out.clip(0, 255).astype(np.uint8)


def environment(packages: str | None = None) -> dict[str, str]:
    """The environment a binary runs in: its own root and built packages, not ones a variable names, and of them only
    `packages` (`RENDER_LAB_ONLY_PACKAGES`), if given."""
    env = dict(os.environ)
    for name in ("RENDER_LAB_ROOT", "RENDER_LAB_PACKAGES", "RENDER_LAB_ONLY_PACKAGES"):
        env.pop(name, None)
    if packages is not None:
        env["RENDER_LAB_ONLY_PACKAGES"] = packages
    return env


def run(options: Options, command: list[str]) -> str | None:
    """Run one command of a binary; None if it succeeded, else the end of its output."""
    options.log.append(" ".join(command))
    try:
        done = subprocess.run(
            command, env=environment(options.packages.get(Path(command[0]))), capture_output=True, text=True,
            timeout=options.timeout, check=False,
        )
    except subprocess.TimeoutExpired:
        return f"timed out after {options.timeout:.0f} s"
    if done.returncode == 0:
        return None
    lines = (done.stderr or done.stdout).strip().splitlines()
    return " / ".join(lines[-3:]) or f"exit status {done.returncode}"


def draw_page(options: Options, binary: Path, still: Still, png: Path) -> str | None:
    """Draw a page or a demonstration's viewer to `png`; None if it was drawn, else why not."""
    png.parent.mkdir(parents=True, exist_ok=True)
    command = [str(binary)]
    if still.package:
        command += ["--package", still.package]
    width, height = options.size
    command += ["home", "--width", str(width), "--height", str(height)]
    command += ["--snapshot", str(png), "--page", still.page or ""]
    error = run(options, command)
    if error is None and not png.is_file():
        return "no PNG written"
    return error


def draw_frames(options: Options, binary: Path, stills: list[Still], pngs: list[Path]) -> list[str | None]:
    """Draw frames of one timeline in one `render` process, each to its PNG; for each, None or why not."""
    with tempfile.TemporaryDirectory(dir=options.out) as scratch:
        width, height = options.size
        frames = ",".join(str(s.frame) for s in stills)
        command = [str(binary), "--package", stills[0].package or "", "render", "--timeline", str(stills[0].timeline)]
        command += ["--resolution", f"{width}x{height}", "--snapshot", frames, "--snapshot-dir", scratch]
        error = run(options, command)
        results: list[str | None] = []
        for still, png in zip(stills, pngs):
            # The renderer names each still by its frame; it moves to the still's place under base/ or head/.
            written = Path(scratch) / f"frame-{still.frame:06d}.png"
            if written.is_file():
                png.parent.mkdir(parents=True, exist_ok=True)
                shutil.move(written, png)
            results.append(None if png.is_file() else (error or "no PNG written"))
        return results


def draw(options: Options, binary: Path, stills: list[Still], side: str) -> dict[str, str | None]:
    """Draw every still with one binary under `out/<side>/`: pages one a process, timeline frames in batches."""
    errors: dict[str, str | None] = {}
    batch: list[Still] = []
    for still in stills + [Still("")]:
        # Frames of one timeline and package gather into a batch; any other still, or the end, draws the batch first.
        key = (still.timeline, still.package)
        if batch and (key != (batch[0].timeline, batch[0].package) or len(batch) == TIMELINE_BATCH):
            pngs = [options.out / side / f"{s.id}.png" for s in batch]
            errors.update(zip((s.id for s in batch), draw_frames(options, binary, batch, pngs)))
            batch = []
        if still.timeline is not None:
            batch.append(still)
        elif still.id:
            errors[still.id] = draw_page(options, binary, still, options.out / side / f"{still.id}.png")
    return errors


def draw_alone(options: Options, binary: Path, still: Still, png: Path) -> str | None:
    """Draw one still alone, a timeline's frame too."""
    if still.timeline is not None:
        return draw_frames(options, binary, [still], [png])[0]
    return draw_page(options, binary, still, png)


def recheck(options: Options, still: Still) -> Result:
    """Draw a differing still again alone with both binaries and compare it outside the base's noise."""
    bases = [decode(options.out / "base" / f"{still.id}.png")]
    heads = [decode(options.out / "head" / f"{still.id}.png")]
    again = options.out / "again" / still.id
    for i in range(1, max(options.repeat_base, 1)):
        # Each further base render shows where the base disagrees with itself.
        png = again.with_name(f"{again.name}.base{i}.png")
        if draw_alone(options, options.base, still, png) is None and decode(png).shape == bases[0].shape:
            bases.append(decode(png))
    png = again.with_name(f"{again.name}.head.png")
    if draw_alone(options, options.head, still, png) is None:
        heads.append(decode(png))
    noise = noise_mask(bases, options.pad) | ignored(still.id, bases[0].shape, options.ignore)
    result = compare(still.id, bases, heads, noise)
    if result.status == "differs" and bases[0].shape == heads[0].shape:
        diff = options.out / "diff" / f"{still.id}.png"
        diff.parent.mkdir(parents=True, exist_ok=True)
        Image.fromarray(difference_image(bases[0], heads[0], noise)).save(diff)
    return result


def check(options: Options, stills: list[Still]) -> list[Result]:
    """Draw the stills with both binaries and compare each; a still that differs is drawn again alone."""
    base_errors = draw(options, options.base, stills, "base")
    head_errors = draw(options, options.head, stills, "head")
    results = []
    for still in stills:
        base_error, head_error = base_errors.get(still.id), head_errors.get(still.id)
        # A still the base cannot draw is new (a page or demonstration the change adds), or failed in both.
        if base_error and head_error:
            results.append(Result(still.id, "failed", note=f"head: {head_error}"))
        elif base_error:
            results.append(Result(still.id, "new", note=f"base: {base_error}"))
        elif head_error:
            results.append(Result(still.id, "head-failed", note=head_error))
        else:
            base = decode(options.out / "base" / f"{still.id}.png")
            head = decode(options.out / "head" / f"{still.id}.png")
            same = pixel_hash(base) == pixel_hash(head)
            results.append(Result(still.id, "match") if same else recheck(options, still))
    return results


def investigations(binary: Path, options: Options) -> list[str]:
    """The packages that hold investigations, as the binary lists them (`--list`, which also brings them up to date)."""
    options.log.append(f"{binary} --list")
    try:
        done = subprocess.run(
            [str(binary), "--list"], env=environment(options.packages.get(binary)), capture_output=True, text=True,
            timeout=options.timeout, check=True,
        )
    except subprocess.TimeoutExpired:
        sys.exit(f"{binary} --list: timed out after {options.timeout:.0f} s")
    except subprocess.CalledProcessError as error:
        lines = (error.stderr or error.stdout or "").strip().splitlines()
        sys.exit(f"{binary} --list: exit status {error.returncode}: {' / '.join(lines[-3:])}")
    return listed_packages(done.stdout)


def listed_packages(listing: str) -> list[str]:
    """The package names a `--list` printed: each line's first word, but none from its line for an empty list."""
    return [line.split()[0] for line in listing.splitlines() if line.strip() and line != NONE_INSTALLED]


def demos(binary: Path, package: str) -> list[str]:
    """A package's demonstrations, in order: its built `demos/index.toml` beside the binary."""
    index = binary.parent / "packages" / package / "demos" / "index.toml"
    if not index.is_file():
        return []
    return list(tomllib.loads(index.read_text(encoding="utf-8")).get("demos", []))


def beat_midpoints(path: Path) -> list[int]:
    """The middle frame of each beat of a built timeline (timeline.json)."""
    timeline = json.loads(path.read_text(encoding="utf-8"))
    return [beat["startFrame"] + beat["frames"] // 2 for beat in timeline["beats"]]


def timeline_stills(spec: str) -> list[Still]:
    """The beat midpoints of a timeline given as `[PACKAGE=]PATH`; a narration package's timeline names its package."""
    # A package name before the first `=` (no `/` in it); otherwise the whole of it is the path, `=` and all.
    package, _, path_text = spec.partition("=")
    if not path_text or not re.fullmatch(r"[A-Za-z0-9_-]+", package):
        package, path_text = "", spec
    path = Path(path_text).resolve()
    if not package:
        # packages/<package>_narration/build/timelines/<lang>/timeline.json is the narration of <package>.
        narration = next((p for p in path.parts if p.endswith("_narration")), None)
        if narration is None:
            sys.exit(f"{spec}: name its package (`<package>=<path>`)")
        package = narration.removesuffix("_narration")
    edition = path.parent.name
    return [Still(f"timeline/{package}/{edition}/frame-{f:06d}", package=package, timeline=path, frame=f)
            for f in beat_midpoints(path)]


def union(first: list[str], second: list[str]) -> list[str]:
    """The names in either list, in the first's order and then the second's."""
    return list(dict.fromkeys(first + second))


def choose(args: argparse.Namespace, options: Options, page_package: str, packages: list[str]) -> list[Still]:
    """The stills the command line asks for: pages (showing `page_package`), the demonstrations of `packages` (unless
    `--package` names them) as either binary lists them, and timelines' midpoints."""
    everything = not (args.pages or args.page or args.demos or args.timeline)
    stills: list[Still] = []
    if everything or args.pages or args.page:
        for page in args.page or DEFAULT_PAGES:
            name = page.replace(":", "-").replace("@", "-")
            stills.append(Still(f"page/{name}", page=page, package=page_package))
    if everything or args.demos:
        for package in args.package or packages:
            for demo in union(demos(options.base, package), demos(options.head, package)):
                # One only the base has (removed, or its package failed to load) is drawn too, and the head fails it.
                stills.append(Still(f"demo/{package}/{demo}", page=f"viewer:{demo}", package=package))
    for spec in args.timeline:
        stills += timeline_stills(spec)
    return stills


def duplicates(stills: list[Still]) -> list[str]:
    """The ids more than one still has (two timelines of one package and edition): their PNGs would overwrite."""
    counts = Counter(s.id for s in stills)
    return sorted(still_id for still_id, n in counts.items() if n > 1)


def outside(stills: list[Still]) -> list[str]:
    """The ids that would write outside the output directory: absolute, with an empty, `.`, or `..` part, or with a
    character Windows reads as a separator or a drive (`\\`, `:`)."""
    return [s.id for s in stills if s.id.startswith("/") or "\\" in s.id or ":" in s.id
            or any(part in ("", ".", "..") for part in s.id.split("/"))]


def checkout_of(binary: Path) -> Path | None:
    """The checkout a binary was built in (`<checkout>/target/release/render-lab`), if it was built in one."""
    checkout = binary.parents[2] if len(binary.parents) > 2 else None
    if checkout is not None and (checkout / "Cargo.toml").is_file() and (checkout / "packages").is_dir():
        return checkout
    return None


def homes(binary: Path) -> tuple[Path, ...]:
    """The directories a binary reads its packages from: its own (the built packages beside it) and, for a build in a
    checkout, the checkout's package sources."""
    checkout = checkout_of(binary)
    return (binary.parent,) if checkout is None else (binary.parent, checkout / "packages")


def source_packages(checkout: Path) -> set[str]:
    """The source packages of a checkout: the directories of its packages/ with a manifest."""
    return {p.name for p in (checkout / "packages").iterdir() if (p / "manifest.toml").is_file()}


def published_packages(checkout: Path) -> set[str] | None:
    """The source packages `git` would publish from a checkout (tracked, or untracked and not ignored); None without
    git. A local package, ignored, is not one of them."""
    try:
        done = subprocess.run(
            ["git", "-C", str(checkout), "ls-files", "--cached", "--others", "--exclude-standard", "-z", "--",
             "packages/*/manifest.toml"],
            capture_output=True, text=True, check=True,
        )
    except (OSError, subprocess.CalledProcessError):
        return None
    return {Path(path).parts[1] for path in done.stdout.split("\0") if len(Path(path).parts) == 3}


def seen_packages(own: Path | None, other: Path | None) -> str | None:
    """The packages a binary built in `own` sees beside one built in `other` (`RENDER_LAB_ONLY_PACKAGES`): those its
    checkout publishes, and those both checkouts hold (a local package copied into the baseline). None, all of them,
    for a binary outside a checkout or without git."""
    if own is None or (published := published_packages(own)) is None:
        return None
    if other is not None:
        published |= source_packages(own) & source_packages(other)
    return ",".join(sorted(published))


def left_out(checkout: Path | None, seen: str | None) -> list[str]:
    """A checkout's source packages a binary does not see (`seen`): local packages the other checkout lacks."""
    if checkout is None or seen is None:
        return []
    return sorted(source_packages(checkout) - set(seen.split(",")))


def write_whole(path: Path, text: str) -> None:
    """Write a file under another name and rename it into place, so a file that exists was written whole."""
    partial = path.with_name(f"{path.name}.partial")
    partial.write_text(text, encoding="utf-8")
    os.replace(partial, path)


def prepare(out: Path, inputs: list[Path], homes: tuple[Path, ...] = ()) -> None:
    """Empty the output directory, only if it is this tool's (its marker file) or empty, holds no input (a binary the
    check runs, a timeline it draws), and lies in no home (where a binary reads its packages: `homes`)."""
    if any(out == i or out in i.parents for i in inputs):
        sys.exit(f"--out {out}: it holds an input of the check (a binary or a timeline)")
    if any(out == h or h in out.parents for h in homes):
        sys.exit(f"--out {out}: it lies where a binary reads its packages (beside it, or its checkout's packages/)")
    if out.exists() and any(out.iterdir()) and not (out / MARKER).is_file():
        sys.exit(f"--out {out}: not empty, and not an output of this tool (no {MARKER}); name another directory")
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    (out / MARKER).write_text("frame_identity.py output; deleted and rewritten by each run\n", encoding="utf-8")


def prune(out: Path, results: list[Result]) -> None:
    """Delete the PNGs of the stills that match, so the output holds only what differs (a CI artifact)."""
    for result in results:
        if result.status == "match":
            for side in ("base", "head"):
                (out / side / f"{result.id}.png").unlink(missing_ok=True)


def report_markdown(results: list[Result], frames_changed: bool, seconds: float) -> str:
    """The report as Markdown: a summary line, and a table of every still that does not simply match."""
    counts = {s: sum(r.status == s for r in results) for s in STATUSES}
    summary = ", ".join(f"{n} {s}" for s, n in counts.items() if n)
    lines = ["## Frame identity", "", f"{len(results)} stills in {seconds / 60:.1f} min: {summary}."]
    if not compared(results):
        lines.append("No still was compared: every one failed to draw, or none was chosen. The check fails.")
    if frames_changed and (counts["differs"] or counts["head-failed"]):
        lines.append("The change says it changes frames (`Frames: changed`): the differences are reported, not failed.")
    shown = [r for r in results if r.status != "match"]
    if shown:
        lines += ["", "| Still | Result | Differing pixels | Box (x0, y0, x1, y1) | Noise pixels | Note |",
                  "|---|---|---:|---|---:|---|"]
        for r in sorted(shown, key=lambda r: (STATUSES.index(r.status), r.id)):
            box = ", ".join(map(str, r.box)) if r.box else ""
            note = " ".join(filter(None, [r.note.replace("|", "\\|"), "(report only)" if r.report_only else ""]))
            lines.append(f"| `{r.id}` | {r.status} | {r.pixels or ''} | {box} | {r.noise or ''} | {note} |")
    return "\n".join(lines) + "\n"


def compared(results: list[Result]) -> bool:
    """Whether any still was drawn by both binaries and compared (not every one failed, or none was chosen)."""
    return any(r.status in COMPARED for r in results)


def failed(results: list[Result], frames_changed: bool) -> bool:
    """Whether the check fails: no still was compared at all; or a still differs, or the head fails one the base
    draws, and no change is intended."""
    if not compared(results):
        return True
    return not frames_changed and any(r.status in ("differs", "head-failed") and not r.report_only for r in results)


def parse_ignore(text: str) -> tuple[str, tuple[int, int, int, int]]:
    """PREFIX@x0,y0,x1,y1: a box (exclusive ends) of known noise in the stills whose id starts with PREFIX."""
    prefix, at, box = text.rpartition("@")
    if not at or not prefix:
        raise argparse.ArgumentTypeError(f"`{text}`: PREFIX@x0,y0,x1,y1, with a prefix (`page/`, `demo/<package>/`)")
    try:
        x0, y0, x1, y1 = (int(v) for v in box.split(","))
    except ValueError:
        raise argparse.ArgumentTypeError(f"`{text}`: the box is four integers, x0,y0,x1,y1") from None
    if not (0 <= x0 < x1 and 0 <= y0 < y1):
        raise argparse.ArgumentTypeError(f"`{text}`: the box needs 0 <= x0 < x1 and 0 <= y0 < y1")
    return (prefix, (x0, y0, x1, y1))


def parse_size(text: str) -> tuple[int, int]:
    """WIDTHxHEIGHT, or 720p and 1080p."""
    presets = {"720p": (1280, 720), "1080p": (1920, 1080)}
    if text in presets:
        return presets[text]
    width, _, height = text.partition("x")
    return (int(width), int(height))


def arguments(argv: list[str] | None) -> argparse.Namespace:
    """The command line."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--base", type=Path, required=True, help="the base build's render-lab binary")
    parser.add_argument("--head", type=Path, required=True, help="the changed build's render-lab binary")
    parser.add_argument("--out", type=Path, required=True,
                        help="where the stills and the report go; emptied first if it is empty or an earlier output")
    parser.add_argument("--pages", action="store_true", help="the homepage's and the viewer's pages")
    parser.add_argument("--page", action="append", default=[], help="a page instead of the default ones (repeatable)")
    parser.add_argument("--page-package", help="the investigation the viewer's pages show (default: the base's first)")
    parser.add_argument("--demos", action="store_true", help="every demonstration of the packages")
    parser.add_argument("--package", action="append", default=[], help="a package whose demonstrations (repeatable)")
    parser.add_argument("--timeline", action="append", default=[], help="[PACKAGE=]PATH: a timeline's beat midpoints")
    parser.add_argument("--resolution", type=parse_size, default=(1280, 720), help="WIDTHxHEIGHT, 720p, 1080p")
    parser.add_argument("--repeat-base", type=int, default=2, help="base renders of a differing still (default 2)")
    parser.add_argument("--pad", type=int, default=16, help="pixels the base's noise is padded by (default 16)")
    parser.add_argument("--timeout", type=float, default=900.0, help="seconds one render may take")
    parser.add_argument("--report-only", action="append", default=[], help="a package whose stills never fail")
    parser.add_argument("--ignore", action="append", default=[], type=parse_ignore,
                        help="PREFIX@x0,y0,x1,y1: a box of known noise in the stills PREFIX starts (repeatable)")
    parser.add_argument("--prune", action="store_true", help="delete the base's and head's PNGs of stills that match")
    parser.add_argument("--frames-changed", action="store_true", help="the change means to change frames: report only")
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = arguments(argv)
    out: Path = args.out.resolve()
    options = Options(args.base.resolve(), args.head.resolve(), out, args.resolution, args.repeat_base, args.pad,
                      args.timeout, args.ignore)
    start = time.monotonic()
    # Each binary sees the packages both can: a local package only one checkout holds would change the pages that list
    # the packages.
    base_checkout, head_checkout = checkout_of(options.base), checkout_of(options.head)
    sides = ((options.base, base_checkout, head_checkout), (options.head, head_checkout, base_checkout))
    for binary, own, other in sides:
        if (seen := seen_packages(own, other)) is not None:
            options.packages[binary] = seen
    omitted = [*left_out(base_checkout, options.packages.get(options.base)),
               *left_out(head_checkout, options.packages.get(options.head))]
    if omitted:
        print(f"frame identity: left out, in one checkout only: {', '.join(sorted(set(omitted)))}", file=sys.stderr)
    # Both binaries list their investigations first: the pages show the base's first unless --page-package names one.
    base_investigations = investigations(options.base, options)
    packages = union(base_investigations, investigations(options.head, options))
    if not base_investigations:
        sys.exit(f"{options.base} lists no investigation (--list)")
    named = [*args.package, *args.report_only, *([args.page_package] if args.page_package else [])]
    if unknown := [name for name in named if name not in packages]:
        sys.exit(f"no investigation in package {', '.join(unknown)}; the binaries list {', '.join(packages)}")
    stills = choose(args, options, args.page_package or base_investigations[0], packages)
    if clashes := duplicates(stills):
        sys.exit(f"stills with the same id (their PNGs would overwrite): {', '.join(clashes[:5])}")
    if escaping := outside(stills):
        sys.exit(f"stills whose id leaves the output directory (a name with `..` or `/`): {', '.join(escaping[:5])}")
    timelines = {s.timeline for s in stills if s.timeline is not None}
    prepare(out, [options.base, options.head, *timelines], homes(options.base) + homes(options.head))
    print(f"frame identity: {len(stills)} stills", file=sys.stderr)
    results = check(options, stills)
    for still, result in zip(stills, results):
        result.report_only = still.package in args.report_only or still.page in TIMED_PAGES
    seconds = time.monotonic() - start
    if args.prune:
        prune(out, results)
    report = {"seconds": seconds, "framesChanged": args.frames_changed, "leftOut": sorted(set(omitted)),
              "size": list(options.size),
              "results": [asdict(r) for r in results], "commands": options.log}
    write_whole(out / "report.json", json.dumps(report, indent=2) + "\n")
    # report.md last, each written whole: its presence says the comparison finished (the CI's summary reads it).
    markdown = report_markdown(results, args.frames_changed, seconds)
    write_whole(out / "report.md", markdown)
    print(markdown)
    return 1 if failed(results, args.frames_changed) else 0


if __name__ == "__main__":
    sys.exit(main())
