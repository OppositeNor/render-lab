"""Standalone inspection commands leave the private RPC session unchanged."""

from functools import partial
import json

from . import Context, Object, Registry, utils

QUERIES = {
    "query_layout": ("Check Rust records against WGSL layouts.", "layout", "--json"),
    "query_values": ("List values, optionally filtering by label and key scope.", "values", "--json"),
    "query_graph": ("Describe the investigation's render graph.", "graph", "--json"),
    "query_resources": ("List installed resources, their paths and sizes.", "resources", "--json"),
    "query_story_keys": ("List the keys a story cue can set.", "story", "keys"),
    "query_story_schema": ("Describe story keys, constraints and defaults.", "story", "schema"),
    "query_text": ("Read a package's resolved text table in the requested language.", "text"),
    "query_choices": ("List choices, their options and generated WGSL constants.", "choices", "--json"),
    "query_actions": ("List actions with arguments and click handlers.", "actions", "--json"),
    "query_clips": ("List animation clips, durations and tracks.", "clips", "--json"),
    "query_images": ("List story images, annotations and GPU image kinds.", "images", "--json"),
    "query_knowledge": ("Check the audience split and optionally list nearby audiences.", "knowledge", "--json"),
    "query_series": ("List series in part order and check knowledge carried across parts.", "series", "--json"),
    "script_stubs": ("List script imports or read a named import's source.", "script", "stubs"),
    "check_scripts": ("Check the investigation's scripts and hooks.", "script", "check"),
}


def query(name: str, ctx: Context, args: Object) -> Object:
    _, *command = QUERIES[name]
    package = args.get("package")
    if name == "query_values":
        command.extend(f"--{key}={args[key]}" for key in ("label", "scope") if key in args)
    elif name == "query_text":
        # The text command takes the package ID, even for a qualified investigation selector.
        command.extend(["--locale=" + args["lang"], "--", args["package"].split(":", 1)[0]])
        package = None
    elif name == "query_knowledge":
        if "known" in args:
            command.append("--known=" + ",".join(args["known"]))
        if args.get("levels"):
            command.append("--levels")
    elif name == "script_stubs" and "name" in args:
        command.extend(["--", args["name"]])
    if name in ("query_graph", "query_knowledge", "query_series"):
        # Checks can print a complete report before failing on problems they found.
        child = utils.run_cli(*command, package=package, env=ctx.env)
        if child.returncode:
            error: Object = {"exitCode": child.returncode, "stderr": child.stderr.decode("utf-8", "replace")}
            try:
                error["report"] = json.loads(child.stdout)
            except (ValueError, RecursionError):
                # A launch or setup failure may have produced no report.
                pass
            return utils.content(error, True)
        return utils.content(json.loads(utils.cli_output(child, *command)))
    report = ctx.cli(*command, package=package)
    if name == "script_stubs":
        return {"content": [{"type": "text", "text": report}], "isError": False}
    return utils.content(report if name == "check_scripts" else json.loads(report))


def register(registry: Registry) -> None:
    registry.add("list_investigations", "List installed investigation packages, paths and titles.",
                 utils.parameters([]), lambda ctx, args: utils.content(ctx.investigations()), gpu=False)
    registry.add("packages", "List all packages and their loading status.", utils.parameters([]),
                 lambda ctx, args: utils.content(json.loads(ctx.cli("packages", "--json"))), gpu=False)
    string = {"type": "string", "minLength": 1}
    schemas = {
        "query_resources": utils.parameters([]),
        "query_series": utils.parameters([]),
        "query_values": utils.parameters(["package"], package=string, label=string, scope=string),
        "query_text": utils.parameters(["package", "lang"], package=string, lang=string),
        "query_knowledge": utils.parameters(["package"], package=string, levels={"type": "boolean"},
                                            known={"type": "array", "items": string, "minItems": 1}),
        "script_stubs": utils.parameters(["package"], package=string, name=string),
    }
    default = utils.parameters(["package"], package={"type": "string"})
    for name, (description, *_) in QUERIES.items():
        registry.add(name, description, schemas.get(name, default), partial(query, name), gpu=False,
                     requires_investigation=name != "query_text")
