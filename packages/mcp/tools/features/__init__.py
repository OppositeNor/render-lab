"""Registration and dispatch for the MCP package's trusted feature modules."""

from collections.abc import Callable
from dataclasses import dataclass
from importlib import import_module
from io import BytesIO
from pathlib import Path
import shutil
import tempfile

from .. import mcp_utils as utils
from ._schema import validate

Object = utils.Object


class Context:
    """One call's output directory. Successful files last until the host removes its root."""

    def __init__(self, root: Path, env: dict[str, str] | None = None) -> None:
        self.root = root
        self.env = env
        self._directory: Path | None = None

    @property
    def directory(self) -> Path:
        if self._directory is None:
            self._directory = Path(tempfile.mkdtemp(dir=self.root))
        return self._directory

    def snapshot(self, page: str, package: str | None = None, *,
                 width: int | None = None, height: int | None = None) -> Path:
        return utils.snapshot(self.directory, page, package, width=width, height=height, env=self.env)

    def cli(self, *args: str, package: str | None = None, timeout: float = 120, stdin: bytes | None = None) -> str:
        return utils.cli(*args, package=package, timeout=timeout, env=self.env, stdin=stdin)

    def investigations(self) -> list[Object]:
        rows = []
        for line in self.cli("--list").splitlines():
            if line and line != "no investigation is installed":
                package, path, title = line.split(None, 2)
                rows.append({"package": package, "path": path, "title": title})
        return rows

    def discard(self) -> None:
        if self._directory is not None:
            shutil.rmtree(self._directory, ignore_errors=True)


def images(paths: list[Path], metadata: Object, *, max_side: int | None = None) -> Object:
    """Return originals in caller order and resize only the images sent over stdio."""
    result = utils.content({**metadata, "originals": [str(path) for path in paths]})
    for path in paths:
        if max_side is None:
            data = path.read_bytes()
        else:
            try:
                from PIL import Image
            except ImportError as exc:
                raise ValueError("max_side requires Pillow in the Render Lab Python environment") from exc
            with Image.open(path) as image:
                image.thumbnail((max_side, max_side))
                buffer = BytesIO()
                image.save(buffer, format="PNG")
                data = buffer.getvalue()
        result["content"].append(utils.png_block(data))
    return result


Handler = Callable[[Context, Object], Object]


@dataclass(frozen=True)
class RpcCall:
    """A request for the host to send over its existing session."""

    method: str
    args: Object


@dataclass(frozen=True)
class Route:
    """Private dispatch information for the host, separate from tools/list."""

    gpu: bool
    method: str | None = None
    handler: Handler | None = None
    concurrent: bool = False
    requires_investigation: bool = True


class Registry:
    def __init__(self, methods: list[Object], env: dict[str, str] | None = None) -> None:
        self.env = env
        self.available = {m["name"]: m for m in methods if m["available"]}
        self.tools: dict[str, Object] = {}
        self.routes: dict[str, Route] = {}

    def add(self, name: str, description: str, schema: Object, handler: Handler, *, gpu: bool,
            concurrent: bool = False, requires_investigation: bool = True) -> None:
        """Register a standalone tool. Its handler returns an MCP tool result."""
        if gpu and concurrent:
            raise ValueError("GPU tools must use the session queue")
        utils.add_tool(self.tools, name, description, schema)
        self.routes[name] = Route(gpu, handler=handler, concurrent=concurrent,
                                  requires_investigation=requires_investigation)

    def session(self, method: str, *, hidden: tuple[str, ...] = ()) -> None:
        """Expose a method only when this connection offers it."""
        if method in self.available:
            entry = self.available[method]
            name = "session_" + method.replace(".", "_")
            utils.add_session_tool(self.tools, name, entry, hidden=hidden)
            self.routes[name] = Route(entry["draws"], method=method)

    def forward(self, name: str, description: str, schema: Object, method: str, prepare: Handler) -> None:
        """Expose a custom schema and translate its arguments for an available RPC method."""
        if method in self.available:
            utils.add_tool(self.tools, name, description, schema)
            self.routes[name] = Route(self.available[method]["draws"], method, prepare)

    def invoke(self, name: str, args: Object, root: Path) -> Object | RpcCall:
        """Run the scheduled handler or hand the host a request for its session."""
        route = self.routes[name]
        if route.handler is None:
            # Direct session calls keep the binary's validation and structured error details.
            assert route.method is not None
            return RpcCall(route.method, args)
        ctx = Context(root, self.env)
        try:
            validate(args, self.tools[name]["inputSchema"], name)
            result = route.handler(ctx, args)
            if route.method is not None:
                return RpcCall(route.method, result)
        except Exception as exc:
            # A feature failure must leave the connection available for the next tool call.
            result = utils.content(str(exc), True)
        if result.get("isError"):
            ctx.discard()
        return result


def catalog(methods: list[Object], *, env: dict[str, str] | None = None) -> Registry:
    """Build a fresh registry on each connection, loading only this package's features."""
    registry = Registry(methods, env)
    for path in sorted(Path(__file__).parent.glob("*.py")):
        if path.stem.startswith("_"):
            continue
        if not path.stem.isidentifier() or path.is_symlink():
            raise ValueError(f"Invalid MCP feature path: {path}")
        module = import_module(f".{path.stem}", __name__)
        module.register(registry)
    return registry
