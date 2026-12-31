"""Standalone inspection commands leave the private RPC session unchanged."""

from functools import partial
import json

from . import Context, Object, Registry, utils

QUERIES = {
    "query_layout": ("Check Rust records against WGSL layouts.", "layout", "--json"),
    "query_values": ("List the investigation's values.", "values", "--json"),
    "query_graph": ("Describe the investigation's render graph.", "graph", "--json"),
    "check_scripts": ("Check the investigation's scripts and hooks.", "script", "check"),
}


def query(name: str, ctx: Context, args: Object) -> Object:
    _, *command = QUERIES[name]
    if name == "query_graph":
        # Graph checks print their report before failing on source-index problems.
        child = utils.run_cli(*command, package=args["package"], env=ctx.env)
        if child.returncode:
            error: Object = {"exitCode": child.returncode, "stderr": child.stderr.decode("utf-8", "replace")}
            try:
                error["report"] = json.loads(child.stdout)
            except (ValueError, RecursionError):
                # A launch or setup failure may have produced no report.
                pass
            return utils.content(error, True)
        return utils.content(json.loads(utils.cli_output(child, *command)))
    report = ctx.cli(*command, package=args["package"])
    return utils.content(report if name == "check_scripts" else json.loads(report))


def register(registry: Registry) -> None:
    registry.add("list_investigations", "List installed investigation packages, paths and titles.",
                 utils.parameters([]), lambda ctx, args: utils.content(ctx.investigations()), gpu=False)
    registry.add("packages", "List all packages and their loading status.", utils.parameters([]),
                 lambda ctx, args: utils.content(json.loads(ctx.cli("packages", "--json"))), gpu=False)
    for name, (description, *_) in QUERIES.items():
        schema = utils.parameters(["package"], package={"type": "string"})
        registry.add(name, description, schema, partial(query, name), gpu=False)
