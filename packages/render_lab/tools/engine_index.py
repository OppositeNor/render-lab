"""What a package's source_index.py shares when it indexes an engine's checkout: finding the checkout, each entry's
line by its token, the line's hash, and the source-index.json it writes.

A package's script holds only its tables (ENTRIES, CHAPTERS, DEMOS, PASSES, MAPPINGS) and the engine it reads:

    sys.path.insert(0, str(LAB / "packages/render_lab/tools"))
    import engine_index
    CHECKOUT = engine_index.ask_checkout("Godot", "GODOT_SOURCE_DIR", "version.py")
    ...
    engine_index.write(LAB / "packages/<package>/source-index.json", CHECKOUT, ENGINE, ENTRIES, CHAPTERS, DEMOS, PASSES, MAPPINGS)

Every entry names a file and a token; the line is the token's only occurrence in the file, so no line number is typed
by hand. A token `anchor >>> text` is the first line holding `text` after the anchor's only line, for lines that
repeat.
"""

import hashlib
import json
import os
import subprocess
from pathlib import Path

Entry = tuple[str, str, str, str, str, list[tuple[str, str]]]


def ask_checkout(engine: str, variable: str, marker: str) -> Path:
    """The engine's source: the environment's `variable`, else where the user says; its root holds `marker`."""
    given = os.environ.get(variable, "")
    if not given:
        # No variable: ask, and stop when there is no one to answer.
        try:
            given = input(f"Where is the {engine} source (the checkout's root)? ").strip()
        except EOFError:
            raise SystemExit(f"set {variable} to the {engine} source (the checkout's root)") from None
    path = Path(given).expanduser().resolve()
    if not (path / marker).is_file():
        raise SystemExit(f"{path}: not the {engine} source (no {marker})")
    return path


def line_hash(text: str) -> str:
    return hashlib.sha256(text.strip().encode()).hexdigest()[:16]


def find(checkout: Path, path: str, token: str) -> int:
    lines = (checkout / path).read_text(encoding="utf-8", errors="replace").splitlines()
    if " >>> " in token:
        # `anchor >>> text`: the first line holding `text` after the anchor's own line.
        anchor, text = token.split(" >>> ", 1)
        start = find(checkout, path, anchor)
        after = [i + 1 for i, l in enumerate(lines) if i + 1 > start and text in l]
        if not after:
            raise SystemExit(f"{path}: `{text}` not found after `{anchor}`")
        return after[0]
    # A plain token must occur exactly once, so its line is never a guess.
    hits = [i + 1 for i, l in enumerate(lines) if token in l]
    if not hits:
        raise SystemExit(f"{path}: `{token}` not found")
    if len(hits) > 1:
        raise SystemExit(f"{path}: `{token}` is ambiguous (lines {hits})")
    return hits[0]


def line_text(checkout: Path, path: str, line: int) -> str:
    return (checkout / path).read_text(encoding="utf-8", errors="replace").splitlines()[line - 1]


def index_entries(checkout: Path, table: list[Entry]) -> dict[str, dict[str, object]]:
    """Each entry's line and its hash (to notice a drifted checkout), with its details' lines."""
    entries: dict[str, dict[str, object]] = {}
    for key, path, token, symbol, inspect, details in table:
        if key in entries:
            raise SystemExit(f"duplicate key {key}")
        if not inspect:
            raise SystemExit(f"{key}: empty text")
        line = find(checkout, path, token)
        detail_list: list[dict[str, object]] = []
        for d_token, note in details:
            d_line = find(checkout, path, d_token)
            detail_list.append({"line": d_line, "lineHash": line_hash(line_text(checkout, path, d_line)), "note": note})
        entries[key] = {"path": path, "line": line, "symbol": symbol, "lineHash": line_hash(line_text(checkout, path, line)), "inspect": inspect, "details": detail_list}
    return entries


def write(out: Path, checkout: Path, engine: dict[str, str], table: list[Entry], chapters: list[tuple[int, str, list[str]]],
          demos: dict[str, list[str]], passes: list[dict[str, object]], mappings: list[dict[str, object]]) -> None:
    """Writes the index of `table` at the checkout's commit to `out`; `engine` is its name, version, license, and note."""
    commit = subprocess.run(["git", "-C", str(checkout), "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    entries = index_entries(checkout, table)
    # Every key a chapter, a demonstration, a mapping, or a pass cites must be an entry.
    cited = [k for _, _, keys in chapters for k in keys] + [k for keys in demos.values() for k in keys]
    cited += [k for m in mappings + passes for k in m["sources"]]
    for k in cited:
        assert k in entries, k
    index = {
        "schema": 1,
        "engine": {"name": engine["name"], "version": engine["version"], "commit": commit, "license": engine["license"], "note": engine["note"]},
        "entries": entries,
        "chapters": [{"number": n, "title": title, "reading": keys} for n, title, keys in chapters],
        "demos": demos,
        "mappings": mappings,
        "passes": passes,
    }
    out.write_text(json.dumps(index, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {out}: {len(entries)} entries at {commit}")
