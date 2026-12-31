"""Offscreen CLI snapshots."""

from . import Context, Object, Registry, images, utils


def snapshot(ctx: Context, args: Object) -> Object:
    png = ctx.snapshot(**args)
    return images([png], {})


def register(registry: Registry) -> None:
    if "snapshot" in registry.tools:
        # The frames module registers its full snapshot tool earlier in filename order.
        return
    size = {"type": "integer", "minimum": 64, "maximum": 8192}
    schema = utils.parameters(["page"], page={"type": "string"}, package={"type": "string"},
                              width=size, height=size)
    registry.add("snapshot", "Render a local offscreen page such as viewer:<demo> or viewer-graph.",
                 schema, snapshot, gpu=True)
