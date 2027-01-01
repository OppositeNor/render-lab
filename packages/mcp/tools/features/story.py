"""Review source stories and prepared editions with the checkout's video tools."""

import json
import os
from pathlib import Path
import subprocess
import sys

from . import Context, Object, Registry, images, utils
from .snapshot import PREVIEW, STRING


def register(registry: Registry) -> None:
    beat = utils.parameters(["package", "beat"], package=STRING, beat=STRING)
    registry.add("beat_explain", "Explain a beat's sentences, cues, channels and takeovers.",
                 beat, beat_explain, gpu=False, concurrent=True)
    registry.add("animation_density", "Check animation counts and gaps in the prepared English timeline.",
                 utils.parameters(["package"], package=STRING), animation_density, gpu=False, concurrent=True)
    registry.add("narration_lint", "Measure the narration and list sentences over the spoken language limits.",
                 utils.parameters(["package"], package=STRING, lang={"enum": ["en", "zh-CN"], "default": "en"}),
                 narration_lint, gpu=False, concurrent=True)
    registry.add("beat_preview", "Render an English beat's indexed stills using only cached narration.",
                 utils.parameters(["package", "beat"], package=STRING, beat=STRING, max_side=PREVIEW),
                 beat_preview, gpu=True)
    registry.add("prepared_compare", "Compare two local directories of saved video outputs.",
                 utils.parameters(["before", "after"], before=STRING, after=STRING),
                 prepared_compare, gpu=False, concurrent=True)


def script(ctx: Context, name: str, *options: str, package: str | None = None) -> Object:
    env = dict(ctx.env if ctx.env is not None else os.environ)
    root = Path(env["RENDER_LAB_ROOT"])
    path = root / "tools/video" / name
    if not path.is_file():
        raise ValueError(f"Story review requires a Render Lab checkout containing {path}")
    command = [sys.executable, "-I", "-B", "-X", "utf8", str(path)]
    if package is not None:
        # Concurrent reports and previews each generate and import their own vocabulary and key list.
        env["RENDER_LAB_VOCAB_DIR"] = str(ctx.directory)
        command.extend(["--binary", env["RENDER_LAB_BIN"], "--package", package.partition(":")[0]])
    preview = name == "build.py"
    if preview:
        # The host holds the checkout's lock until this worker finishes.
        env["RENDER_LAB_PREVIEW_LOCK"] = str(root / "target/release/.cargo-lock")
        command.extend(["--cached-audio-only", "--prepare-dir", str(ctx.directory)])
    with subprocess.Popen([*command, *options], env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, start_new_session=os.name == "posix") as child:
        try:
            stdout, stderr = child.communicate(timeout=600 if preview else 120)
        except subprocess.TimeoutExpired:
            # A timed-out builder may still have a renderer using the GPU.
            child.kill()
            child.wait()
            if os.name == "posix":
                utils.stop_session(child.pid)
            raise RuntimeError(f"{name} timed out") from None
    report = {"exitCode": child.returncode, "stdout": stdout.decode("utf-8"), "stderr": stderr.decode("utf-8", "replace")}
    return utils.content(report) | {"isError": child.returncode != 0}


def beat_explain(ctx: Context, args: Object) -> Object:
    return script(ctx, "check.py", "--explain", args["beat"], package=args["package"])


def animation_density(ctx: Context, args: Object) -> Object:
    return script(ctx, "check.py", "--animations", package=args["package"])


def narration_lint(ctx: Context, args: Object) -> Object:
    return script(ctx, "lint.py", "--lang", args.get("lang", "en"), package=args["package"])


def prepared_compare(ctx: Context, args: Object) -> Object:
    paths = [Path(args[key]).absolute() for key in ("before", "after")]
    for path in paths:
        if not path.is_dir():
            raise ValueError(f"Expected a saved output directory at {path}")
    return script(ctx, "compare.py", *(str(path) for path in paths))


def beat_preview(ctx: Context, args: Object) -> Object:
    beat = args["beat"]
    if beat in (".", "..") or any(c in beat for c in "/\\:") or beat.startswith("-"):
        raise ValueError("Expected a beat ID")
    result = script(ctx, "build.py", "--preview", beat, package=args["package"])
    if result["isError"]:
        return result
    folder = ctx.directory / "video/en/preview" / beat
    frames = json.loads((folder / "index.json").read_bytes())
    return images([folder / frame["file"] for frame in frames], {"frames": frames}, max_side=args.get("max_side"))
