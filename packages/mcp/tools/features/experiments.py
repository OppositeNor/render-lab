"""Experiment planning, task-backed runs and reports."""

import json
import os
from pathlib import Path
import subprocess
import sys

from . import Context, Object, Registry, images, utils

STRING = {"type": "string", "minLength": 1}
EXPERIMENT = {
    "type": "string",
    "minLength": 1,
    "description": "an experiment file path, a package resource key `<package>.experiment/<name>`, or inline TOML text",
}
REPORT_TIMEOUT = 180


def require_text(value: object, field: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"Expected a nonblank {field}")
    return value


def existing_file(ctx: Context, value: str) -> bool:
    path = Path(value)
    try:
        if path.is_file():
            return True
        root = ctx.env.get("RENDER_LAB_ROOT") if ctx.env else None
        return bool(root and (Path(root) / path).is_file())
    except (OSError, ValueError):
        return False


def locate_path(ctx: Context, experiment: str) -> str:
    """Resolve a local file named relative to the lab root when it is not relative to the server's directory."""
    path = Path(experiment)
    if path.is_file() or path.is_absolute():
        return experiment
    root = ctx.env.get("RENDER_LAB_ROOT") if ctx.env else None
    if root:
        rooted = Path(root) / path
        if rooted.is_file():
            return str(rooted)
    return experiment


def materialize(ctx: Context, value: object) -> str:
    """Write inline TOML into this call's folder; otherwise return a path or resource key."""
    experiment = require_text(value, "experiment")
    text = experiment.lstrip()
    inline = "\n" in experiment or "\r" in experiment or text.startswith("[")
    # A single-line TOML assignment is distinct from paths and resource keys unless a path with `=` exists.
    if not inline and "=" in experiment and not existing_file(ctx, experiment):
        inline = True
    if inline:
        path = ctx.directory / "experiment.toml"
        path.write_text(experiment, encoding="utf-8")
        return str(path)
    return locate_path(ctx, experiment)


def plan(ctx: Context, args: Object) -> Object:
    source = materialize(ctx, args["experiment"])
    output = ctx.cli("experiment", "--dry-run", "--json", "--", source, package=args["package"])
    return utils.content(json.loads(output))


def prepare_run(ctx: Context, args: Object) -> Object:
    return {"package": args["package"], "file": materialize(ctx, args["experiment"])}


def run_directory(ctx: Context, value: object) -> Path:
    given = require_text(value, "dir")
    directory = Path(given)
    if not directory.is_dir():
        root = ctx.env.get("RENDER_LAB_ROOT") if ctx.env else None
        if root and not directory.is_absolute():
            rooted = Path(root) / directory
            if rooted.is_dir():
                directory = rooted
    if not directory.is_dir():
        raise ValueError(f"No experiment output directory at {given}")
    if not (directory / "results.json").is_file():
        raise ValueError(f"No results.json in {directory}")
    return directory.resolve()


def report_script(ctx: Context) -> Path:
    env = ctx.env or {}
    bases: list[Path] = []
    root = env.get("RENDER_LAB_ROOT")
    if root:
        bases.append(Path(root))
    binary = env.get("RENDER_LAB_BIN")
    if binary:
        path = Path(binary).resolve()
        if path.parent.name == "release" and path.parent.parent.name == "target":
            bases.append(path.parents[2])
    relative = Path("tools/experiments/report.py")
    for base in bases:
        candidate = base / relative
        if candidate.is_file():
            return candidate.resolve()
    raise RuntimeError("tools/experiments/report.py was not found; experiment_report needs a Render Lab checkout")


def run_report_script(ctx: Context, script: Path, directory: Path, out: Path) -> Object:
    command = [sys.executable, "-X", "utf8", str(script), str(directory), "--out", str(out), "--json"]
    env = ctx.env if ctx.env is not None else os.environ
    try:
        child = subprocess.run(command, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=REPORT_TIMEOUT)
    except subprocess.TimeoutExpired as exc:
        raise RuntimeError(f"Experiment report timed out after {REPORT_TIMEOUT}s") from exc
    if child.returncode:
        detail = child.stderr[-4096:].decode("utf-8", "replace").strip()
        raise RuntimeError(f"Experiment report exited with {child.returncode}: {detail}")
    try:
        payload = json.loads(child.stdout.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as exc:
        raise RuntimeError("Experiment report did not print JSON") from exc
    if not isinstance(payload, dict):
        raise RuntimeError("Experiment report returned invalid JSON")
    return payload


def report(ctx: Context, args: Object) -> Object:
    directory = run_directory(ctx, args["dir"])
    out = ctx.directory / "report"
    payload = run_report_script(ctx, report_script(ctx), directory, out)
    generated = payload.pop("images", None)
    if not isinstance(generated, list) or not all(isinstance(item, str) for item in generated):
        raise RuntimeError("Experiment report returned invalid image paths")
    paths = [Path(item) for item in generated]
    for path in paths:
        if not path.is_file():
            raise RuntimeError(f"Experiment report did not write {path}")
    return images(paths, payload)


def register(registry: Registry) -> None:
    inputs = utils.parameters(["package", "experiment"], package=STRING, experiment=EXPERIMENT)
    registry.add("experiment_plan", "List the runs an experiment would make without drawing frames.",
                 inputs, plan, gpu=False)
    registry.forward(
        "experiment_run",
        "Run an experiment into the server's folder; MCP tasks report progress and can be cancelled.",
        inputs, "experiment", prepare_run,
    )
    registry.add("experiment_report", "Build an experiment run's report: tables as JSON and plots as PNG images.",
                 utils.parameters(["dir"], dir=STRING), report, gpu=False)
