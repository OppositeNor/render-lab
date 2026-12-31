"""Run the lab's checks in separate processes, preserving reports even on a failing exit."""

import json
from pathlib import Path
import re
import subprocess

from . import Context, Object, Registry, utils

Child = subprocess.CompletedProcess[bytes]
STRING = {"type": "string", "minLength": 1}
KEYS = {"type": "array", "items": {"type": "object"}}
JSON_INPUT = {"oneOf": [{"type": "object"}, STRING]}


def register(registry: Registry) -> None:
    package = utils.parameters(["package"], package=STRING)
    registry.add("selftest", "Check the investigation on the GPU and return every comparison.",
                 utils.parameters(["package"], package=STRING, timeline=STRING), selftest, gpu=True)
    registry.add("script_check", "Check the investigation's scripts and list their hooks.",
                 package, script_check, gpu=False, concurrent=True)
    registry.add("math_check", "Check math scene motion and layout in demos or a timeline file.",
                 utils.parameters(["package"], package=STRING, scene=STRING, timeline=STRING),
                 math_check, gpu=False, concurrent=True)
    registry.add("formulas", "Check formula typesetting in local Fluent and timeline files.",
                 utils.parameters(["files"], files={"type": "array", "items": STRING, "minItems": 1}),
                 formulas, gpu=False, concurrent=True)
    registry.add("i18n_check", "Check installed translations for missing keys and unsupported glyphs.",
                 utils.parameters([]), i18n_check, gpu=False, concurrent=True)
    story = utils.parameters(["package"], package=STRING, document=JSON_INPUT, timeline=JSON_INPUT)
    story["oneOf"] = [{"type": "object", "required": [field]} for field in ("document", "timeline")]
    registry.add("story_check", "Check a cue document or measured timeline supplied as a JSON object or JSON text.",
                 story, story_check, gpu=False, concurrent=True)
    schema = utils.parameters(["mode"], mode={"enum": ["ir", "vocab"]}, package=STRING,
                              document={"type": "string"}, name=STRING, keys=KEYS,
                              imports={"type": "object", "additionalProperties": STRING})
    schema["oneOf"] = [
        {"type": "object", "required": ["document"], "properties": {"mode": {"enum": ["ir"]}, "name": False}},
        {"type": "object", "required": ["name", "keys"],
         "properties": {"mode": {"enum": ["vocab"]}, "document": False}},
    ]
    registry.add("lamlet", "Evaluate inline Lamlet source (ir) or generate a named vocabulary from keys (vocab).",
                 schema, lamlet, gpu=False, concurrent=True)


def location(message: str) -> Object:
    match = re.search(r"at line (\d+) column (\d+)", message)
    return {"line": int(match[1]), "column": int(match[2])} if match else {}


def diagnostics(stderr: str) -> list[Object]:
    problems = []
    for line in stderr.splitlines():
        # Lamlet may print multiple locations, each followed by an indented excerpt or note.
        if not line or line[0].isspace():
            continue
        match = re.match(r"^(.+?):(\d+):(\d+): (.+)", line)
        if match:
            problems.append({"file": match[1], "line": int(match[2]), "column": int(match[3]), "message": match[4]})
        else:
            problem = {"message": line, **location(line)}
            if "line" in problem and ": " in line:
                problem["file"] = line.removeprefix("Error: ").split(": ", 1)[0]
            problems.append(problem)
    return problems


def result(child: Child, report: object, problems: list[Object]) -> Object:
    passed = child.returncode == 0 and not problems
    data: Object = {"passed": passed, "exitCode": child.returncode, "report": report, "problems": problems}
    if not passed:
        stderr = child.stderr.decode("utf-8", "replace").replace("\r\n", "\n")
        detail = utils.PACKAGE_NOTICE.sub("", stderr).strip()
        if detail:
            data["stderr"] = detail
        if not problems:
            problems.extend(diagnostics(detail or f"Render Lab exited with {child.returncode}"))
    # Keep the structured findings available to clients even when the check failed.
    return utils.content(data) | {"isError": not passed}


def json_report(child: Child) -> object:
    if not child.stdout and child.returncode:
        return None
    return json.loads(child.stdout)


def selftest(ctx: Context, args: Object) -> Object:
    path = ctx.directory / "report.json"
    command = ["selftest", "--report", str(path), "--work-dir", str(ctx.directory / "work")]
    if "timeline" in args:
        command.extend(["--timeline", args["timeline"]])
    child = utils.run_cli(*command, package=args["package"], env=ctx.env, timeout=600)
    if not path.is_file():
        if not child.returncode:
            raise RuntimeError("Selftest did not produce a report")
        return result(child, None, [])
    report = json.loads(path.read_bytes())
    problems = [{"message": check["name"], **check} for check in report["checks"] if not check["passed"]]
    if not report["passed"] and not problems:
        problems.append({"message": "Selftest failed"})
    return result(child, report, problems)


def script_check(ctx: Context, args: Object) -> Object:
    child = utils.run_cli("script", "check", package=args["package"], env=ctx.env)
    return result(child, child.stdout.decode("utf-8").splitlines(), [])


def math_check(ctx: Context, args: Object) -> Object:
    command = ["script", "math"]
    for option in ("scene", "timeline"):
        if option in args:
            command.extend(["--" + option, args[option]])
    child = utils.run_cli(*command, package=args["package"], env=ctx.env)
    lines = child.stdout.decode("utf-8").splitlines()
    problems = []
    scene = ""
    for line in lines:
        if line.startswith("  "):
            # Each indented finding belongs to the preceding scene and time range.
            rule, _, detail = line.strip().partition(" ")
            problems.append({"scene": scene, "rule": rule, "message": detail.strip()})
        else:
            scene = line.rsplit(": ", 1)[0]
    return result(child, lines, problems)


def formulas(ctx: Context, args: Object) -> Object:
    files = [str(Path(name).absolute()) for name in args["files"]]
    child = utils.run_cli("formulas", "--check", *files, env=ctx.env)
    report = json_report(child)
    problems = []
    for entry in report or []:
        if entry["error"]:
            problems.append({"message": entry["error"], **entry})
    return result(child, report, problems)


def i18n_check(ctx: Context, args: Object) -> Object:
    child = utils.run_cli("i18n", "--check", env=ctx.env)
    report = json_report(child)
    problems = []
    for row in report or []:
        source = {"package": row["package"], "locale": row["locale"]}
        if row["status"] == "complete":
            problems.extend({**source, "key": key, "message": "Missing translation"} for key in row["missing"])
        problems.extend({**source, **glyph, "message": "Missing glyph"} for glyph in row["unglyphed"])
    return result(child, report, problems)


def story_check(ctx: Context, args: Object) -> Object:
    timeline = "timeline" in args
    document = args["timeline" if timeline else "document"]
    text = document if isinstance(document, str) else utils.encode(document)
    command = ["story", "check", "-"]
    if timeline:
        command.append("--timeline")
    child = utils.run_cli(*command, package=args["package"], stdin=text.encode("utf-8"), env=ctx.env)
    report = json_report(child)
    if report is None:
        return result(child, None, [])
    if report.get("renderLabStoryCheck") != 1 or report.get("ok") != (child.returncode == 0):
        raise ValueError("Inconsistent story check response")
    problems = []
    for diagnostic in report["diagnostics"]:
        if diagnostic["severity"] == "error":
            # JSON parse errors carry the input position only in the message.
            position = location(diagnostic["message"]) if diagnostic["line"] is None else {}
            problems.append(diagnostic | position)
    return result(child, report, problems)


def lamlet(ctx: Context, args: Object) -> Object:
    mode = args["mode"]
    source = ctx.directory / "document.lam"
    keys = ctx.directory / "keys.json"
    if "keys" in args:
        keys.write_text(utils.encode(args["keys"]), encoding="utf-8")
    command = ["lamlet", mode]
    if mode == "ir":
        source.write_text(args["document"], encoding="utf-8")
        command.append(str(source))
        if "keys" in args:
            command.extend(["--keys", str(keys)])
    else:
        if args["name"].startswith("-"):
            raise ValueError("Expected a vocabulary name")
        command.extend([args["name"], str(keys)])
    for name, path in args.get("imports", {}).items():
        if not name or "=" in name or name.startswith("-"):
            raise ValueError("Expected a Lamlet import name")
        command.extend(["--import", f"{name}={path}"])
    child = utils.run_cli(*command, package=args.get("package"), env=ctx.env)
    if child.returncode:
        # Keep generated vocabulary locations distinct from the input key list.
        child.stderr = child.stderr.replace(str(keys).encode() + b": ", b"").replace(str(source).encode(), b"document.lam")
        return result(child, None, [])
    if mode == "vocab":
        return result(child, child.stdout.decode("utf-8"), [])

    def inline_location(node: Object) -> Object:
        if node.get("file") == str(source):
            node["file"] = "document.lam"
        return node

    return result(child, json.loads(child.stdout, object_hook=inline_location), [])
