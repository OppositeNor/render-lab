"""Session methods offered by the private stdio host."""

from . import Registry


def register(registry: Registry) -> None:
    hidden = {"experiment": ("out",), "selftest": ("workDir", "ffmpeg")}
    for method in registry.available:
        registry.session(method, hidden=hidden.get(method, ()))
