"""Session methods offered by the private stdio host."""

from . import Registry


def register(registry: Registry) -> None:
    for method in (
        "investigations", "packages", "open", "step", "read", "images.list",
        "values.list", "values.set", "camera.get", "camera.set", "graph", "perf",
    ):
        registry.session(method)
