"""Offscreen snapshots and the page arguments shared with image comparisons."""

from . import Context, Object, Registry, images, utils

STRING = {"type": "string", "minLength": 1}
DIMENSION = {"type": "integer", "minimum": 64, "maximum": 8192}
PREVIEW = {"type": "integer", "minimum": 1,
           "description": "Limit the longest returned side in pixels. Originals stay full size."}
PAGE = dict(page=STRING, package=STRING, width=DIMENSION, height=DIMENSION)


def page_help(registry: Registry) -> str:
    fallback = "See home --help for page syntax, including viewer:<demo>."
    try:
        lines = iter(utils.cli("home", "--help", env=registry.env).splitlines())
    except (OSError, RuntimeError):
        # Missing optional help must not prevent the rest of the catalog from loading.
        return fallback
    for line in lines:
        if line.strip().startswith("--page "):
            # Keep the feature pages that the binary appends to the option's long help.
            description = []
            for line in lines:
                if line.lstrip().startswith("-"):
                    break
                description.extend(line.split())
            return " ".join(description)
    return fallback


def check_names(args: Object) -> None:
    for key, value in args.items():
        if isinstance(value, dict):
            check_names(value)
        elif isinstance(value, str) and not value.strip():
            raise ValueError(f"Expected a nonblank value for {key}")


def snapshot(ctx: Context, args: Object) -> Object:
    check_names(args)
    path = ctx.snapshot(args["page"], args.get("package"), width=args.get("width"), height=args.get("height"))
    return images([path], {"path": str(path)}, max_side=args.get("max_side"))


def register(registry: Registry) -> None:
    registry.add("snapshot", "Render an offscreen PNG. MCP excludes viewer-remote and "
                 "select-download-install from the CLI pages. " + page_help(registry),
                 utils.parameters(["page"], **PAGE, max_side=PREVIEW), snapshot, gpu=True)
