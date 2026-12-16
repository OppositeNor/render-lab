"""Properties every `render-lab rpc` session should hold, checked over every value, demonstration, and method.

    python3 tools/rpc_properties.py --all
    python3 tools/rpc_properties.py --phase values --package godot_ssr

The checks need the release binary built (`target/release/render-lab`) and a GPU. They drive the session with the
client of `tools/rpc_check.py`, which checks each method against the CLI's own stills; these check what must hold
for any input instead, read from the session's own answers (`investigations`, `values.list`, `graph`,
`describe`), so they cover every investigation without code of its own. A phase's checks print `ok` lines and
the run fails on the first property that does not hold.

Phases:
`values`: every value of a demonstration refuses wrong types, unknown options, and numbers outside its range with
its error code, with a good value of it already in place; a wrapping value wraps; the session draws at each end of
every range; and a refused call changes nothing: a camera value leaves the camera as it was (`camera.get`), a value
that shows in the frame draws the same frame again, and a call's good key is not applied.
`state`: a demonstration opens to the same frame again, draws the same frames twice, forgets the values set
before it was reopened, sees yaw 180 as -180, and comes back the same after the investigation's other
demonstrations and another investigation.
`graph`: the frame graph has no errors, and every resource an edge names reads in the inspector, downscaled,
without changing the frame.
`protocol`: lines that are no request, unknown methods, and each method's parameters against its own schema in
`describe` are refused with their codes; a notification is never answered; the session still draws afterwards.

`--all` runs them in order, `--package` (repeatable) narrows the investigations they cover.
"""

from __future__ import annotations

import argparse
import json
import sys
from collections.abc import Callable
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from rpc_check import (  # noqa: E402
    DEFAULT_BINARY,
    ROOT,
    TRANSPORTS,
    CheckError,
    Client,
    Json,
    fail,
    note,
    package_arg,
    read_image,
    same,
)

PHASES = ["values", "state", "graph", "protocol"]
# Frames drawn before a frame is compared, so the comparison covers what accumulates over frames too.
STEPS = 12
# The longer side of a read that only has to succeed: small, so a sweep over every value stays quick.
SMALL = 32
# Values whose ends are not drawn: the frame size, whose upper end redraws the whole frame at 4096 pixels square.
UNDRAWN_ENDS = ("frame.",)
# How many of an investigation's values are tried for one whose setting changes the frame.
CANDIDATES = 12
# The share of the frame a value must change before its frame can witness what the session did to it: a stochastic
# demonstration's frames differ by a handful of pixels of their own, which could otherwise pass for a change.
VISIBLE = 0.001


def investigations(client: Client, packages: list[str]) -> list[Json]:
    """The available investigations, or those of `packages`."""
    available = [i for i in client.request("investigations") if i.get("available")]
    if packages:
        available = [i for i in available if i["package"] in packages]
    if not available:
        named = f" of {', '.join(packages)}" if packages else ""
        fail(f"no available investigation{named}")
    return available


def open_demo(client: Client, investigation: Json, demo: str) -> Json:
    return client.request("open", {"package": package_arg(investigation), "demo": demo})


def viewport(client: Client, max_side: int | None = None) -> np.ndarray:
    params: Json = {"target": "viewport"}
    if max_side is not None:
        params["maxSide"] = max_side
    return read_image(client.request("read", params))


def stepped(client: Client, frames: int = STEPS) -> np.ndarray:
    """The viewport after `frames` more frames."""
    client.request("step", {"frames": frames})
    return viewport(client)


def error_of(answer: Json, code: int, what: str, kind: str | None = None) -> Json:
    """The error `answer` carries, failing unless it has `code` (and the data's `kind`, when given)."""
    error = answer.get("error")
    if error is None:
        fail(f"{what} was accepted: {json.dumps(answer)[:300]}")
    if error.get("code") != code or (kind is not None and error.get("data", {}).get("kind") != kind):
        fail(f"{what} answered {json.dumps(error)[:300]}, not {code}{f' {kind}' if kind else ''}")
    return error


# The values phase.


def dimension(entry: Json) -> int:
    """How many numbers a value is: a vector's components, else one."""
    return len(entry.get("components") or []) or 1


def ranges(entry: Json) -> list[list[float]]:
    return entry.get("componentRanges") or ([entry["range"]] if entry.get("range") else [])


def integer(entry: Json) -> bool:
    return entry["type"] in ("u32", "i32")


def good_value(entry: Json) -> Any:
    """A value `entry` takes, as JSON: a choice's first option, a flag set, else a quarter into each range (or
    its default without one)."""
    if entry.get("choices"):
        return entry["choices"][0]
    if entry["type"] == "bool":
        return True
    default = entry.get("default") or []
    numbers = []
    for i in range(dimension(entry)):
        # A component's range is its own, or the value's one range; without one, its default stands.
        bounds = ranges(entry)
        if bounds:
            low, high = bounds[min(i, len(bounds) - 1)]
            number = low + (high - low) / 4.0
            numbers.append(float(round(number)) if integer(entry) else number)
        else:
            numbers.append(default[i] if i < len(default) else 0.0)
    return numbers if dimension(entry) > 1 else numbers[0]


def as_numbers(value: Any) -> list[float] | None:
    """A read-back or a set value as numbers: a flag 1 or 0, a vector its components."""
    if isinstance(value, bool):
        return [1.0 if value else 0.0]
    if isinstance(value, (int, float)):
        return [float(value)]
    if isinstance(value, list) and all(isinstance(n, (int, float)) for n in value):
        return [float(n) for n in value]
    return None


def reads_back(entry: Json, back: Any, wanted: Any) -> bool:
    """Whether `back` is the value `wanted` set: a choice by its option's index, numbers to a float's precision."""
    if isinstance(wanted, str):
        wanted = float(entry["choices"].index(wanted))
    got, expected = as_numbers(back), as_numbers(wanted)
    if got is None or expected is None or len(got) != len(expected):
        return False
    return all(abs(a - b) <= 1e-4 * max(1.0, abs(b)) for a, b in zip(got, expected))


def wrong_types(entry: Json) -> list[Any]:
    """JSON that `entry` refuses as a whole value: a string (an unknown option, for a choice), null, and an
    array of the wrong length (a number, for a vector)."""
    wrong: list[Any] = [None, [1.0] * (dimension(entry) + 1)]
    wrong.append("no-such-option" if entry.get("choices") else "not a value")
    if dimension(entry) > 1:
        wrong.append(1.0)
    return wrong


def set_good(client: Client, entry: Json, what: str) -> None:
    """Sets `entry` to its good value and checks it reads back."""
    wanted = good_value(entry)
    back = client.request("values.set", {"values": {entry["key"]: wanted}})["values"].get(entry["key"])
    if not reads_back(entry, back, wanted):
        fail(f"{entry['key']}: {what}, {json.dumps(wanted)} read back {json.dumps(back)}")


def check_wrong_types(client: Client, entry: Json) -> None:
    key = entry["key"]
    for wrong in wrong_types(entry):
        # The good value is in place first, so a refusal is the only thing that could change it.
        set_good(client, entry, f"before refusing {json.dumps(wrong)}")
        answer = client.call("values.set", {"values": {key: wrong}})
        error_of(answer, -32602, f"{key} = {json.dumps(wrong)}", "bad-value")
    set_good(client, entry, "after every refusal")


def check_range(client: Client, entry: Json) -> None:
    """Outside each component's range: refused with the range, or wrapped into it for a wrapping value."""
    channels = entry.get("components") or [entry["key"]]
    for channel, (low, high) in zip(channels, ranges(entry) * len(channels)):
        span = high - low
        if entry.get("wrap") and span > 0:
            # A wrapping value comes back in its range, a quarter span past its start.
            back = client.request("values.set", {"values": {channel: high + span / 4.0}})["values"].get(channel)
            if back is None or abs(back - (low + span / 4.0)) > 1e-3 * max(1.0, span):
                fail(f"{channel} = {high + span / 4.0} wrapped to {back}, not {low + span / 4.0}")
            continue
        outsides = [low - max(span, 1.0), high + max(span, 1.0)]
        if entry["type"] == "u32" and low >= 0:
            # A negative number too small for an f32 still counts as negative, not as zero.
            outsides.append(-1e-50)
        for outside in outsides:
            set_good(client, entry, f"before refusing {channel} = {outside}")
            answer = client.call("values.set", {"values": {channel: outside}})
            error = error_of(answer, -32006, f"{channel} = {outside}", "out-of-range")
            if error["data"].get("range") != [low, high]:
                fail(f"{channel}'s out-of-range error names {error['data'].get('range')}, not {[low, high]}")
    set_good(client, entry, "after every refusal")


def check_ends(client: Client, entry: Json) -> None:
    """The session draws a frame at each end of a scalar's range."""
    if dimension(entry) > 1 or not ranges(entry) or entry["key"].startswith(UNDRAWN_ENDS):
        return
    low, high = ranges(entry)[0]
    for end in (low, high):
        client.request("values.set", {"values": {entry["key"]: end}})
        client.request("step", {"frames": 1})
        viewport(client, SMALL)


def camera_refusals(entry: Json) -> list[tuple[str, Json, int, str]]:
    """Calls a camera value must refuse: each wrong type, and each side of its range unless it wraps."""
    refused: list[tuple[str, Json, int, str]] = [
        (f"a wrong-typed value ({json.dumps(wrong)})", wrong, -32602, "bad-value") for wrong in wrong_types(entry)
    ]
    if ranges(entry) and not entry.get("wrap"):
        low, high = ranges(entry)[0]
        span = max(high - low, 1.0)
        refused.append(("a number below its range", low - span, -32006, "out-of-range"))
        refused.append(("a number above its range", high + span, -32006, "out-of-range"))
        if entry["type"] == "u32" and low >= 0:
            refused.append(("a negative number too small for an f32", -1e-50, -32006, "out-of-range"))
    return refused


def check_camera_values(client: Client, values: list[Json]) -> None:
    """A refused camera value leaves the camera as it was: `camera.get` answers the same before and after each of
    the calls the value must refuse."""
    checked = 0
    for entry in values:
        if not entry["key"].startswith(("camera.", "freeCamera.")):
            continue
        # The camera's own state is readable, so this is the one place a refused value's retention is exact.
        set_good(client, entry, "before refusing a camera value")
        before = client.request("camera.get")
        for what, value, code, kind in camera_refusals(entry):
            answer = client.call("values.set", {"values": {entry["key"]: value}})
            error_of(answer, code, f"{entry['key']} with {what}", kind)
            if client.request("camera.get") != before:
                fail(f"{entry['key']} changed the camera after refusing {what}")
        checked += 1
    if checked:
        note(f"{checked} camera values keep the camera through every refused value")


def differing(a: np.ndarray, b: np.ndarray) -> int:
    """How many of the frame's pixels differ between `a` and `b`; all of the larger one's when their sizes differ (a
    value that resizes the scene area)."""
    if a.shape != b.shape:
        return max(a.shape[0] * a.shape[1], b.shape[0] * b.shape[1])
    return int(np.count_nonzero(np.any(a != b, axis=2)))


def same_state(got: np.ndarray, drawn: np.ndarray, other: np.ndarray, what: str) -> None:
    """`got` drew `drawn`'s state, not `other`'s: a frame of a stochastic demonstration carries a few pixels of
    noise of its own, so only a difference far below the one between the two states is allowed."""
    if got.shape != drawn.shape:
        fail(f"{what}: shape {got.shape} != {drawn.shape}")
    close, apart = differing(got, drawn), differing(got, other)
    if close and close * 4 >= apart:
        fail(f"{what}: {close} pixels differ from the frame it should repeat, {apart} from the other state's")


def visible_value(
    client: Client, investigation: Json, demo: str, values: list[Json], minimum: float = 0.0
) -> tuple[str, Any] | None:
    """A ranged value of the investigation's own, and a setting of it, that changes the demonstration's frame by at
    least `minimum` of its pixels (by any amount without one)."""
    open_demo(client, investigation, demo)
    first = stepped(client)
    candidates = [
        e for e in values if ranges(e) and dimension(e) == 1 and not e["key"].startswith(("camera.", "freeCamera.", "frame."))
    ]
    for entry in candidates[:CANDIDATES]:
        low, high = ranges(entry)[0]
        default = (entry.get("default") or [low])[0]
        wanted = high if abs(high - default) > abs(low - default) else low
        open_demo(client, investigation, demo)
        client.request("values.set", {"values": {entry["key"]: wanted}})
        frame = stepped(client)
        needed = int(frame.shape[0] * frame.shape[1] * minimum) if minimum else 1
        if differing(frame, first) < needed:
            continue
        return entry["key"], wanted
    return None


def check_refused_call_changes_nothing(client: Client, investigation: Json, demo: str, values: list[Json]) -> None:
    """A refused call changes nothing: the frame a good key, or a value already set, draws is drawn again."""
    found = visible_value(client, investigation, demo, values, VISIBLE)
    if found is None:
        note(f"{investigation['package']}: no value of its first {CANDIDATES} changes {demo}'s frame enough; refused-call check skipped")
        return
    key, wanted = found
    entry = next(e for e in values if e["key"] == key)
    low, high = ranges(entry)[0]
    span = high - low
    # The two frames a refusal must leave alone: the value unset, and the value set to the one that shows.
    open_demo(client, investigation, demo)
    unset = stepped(client)
    open_demo(client, investigation, demo)
    client.request("values.set", {"values": {key: wanted}})
    applied = stepped(client)
    # A call refused whole applies none of its keys, so the frame with the value unset is drawn again.
    open_demo(client, investigation, demo)
    answer = client.call("values.set", {"values": {key: wanted, "no.such.key": 1.0}})
    error_of(answer, -32005, f"a call with an unknown key beside {key}", "unknown-value")
    same_state(stepped(client), unset, applied, f"{key} after a call with an unknown key")
    # A refused value leaves the value as it was, so the frame the good value draws is drawn again.
    refused: list[tuple[str, Any, int, str]] = [("a wrong-typed value", wrong_types(entry)[0], -32602, "bad-value")]
    if not entry.get("wrap"):
        # A clamped value would land on the end nearest the refused number, so that end is not the wanted one.
        outside = high + max(span, 1.0) if wanted == low else low - max(span, 1.0)
        refused.append(("a number outside its range", outside, -32006, "out-of-range"))
    for what, value, code, kind in refused:
        open_demo(client, investigation, demo)
        client.request("values.set", {"values": {key: wanted}})
        error_of(client.call("values.set", {"values": {key: value}}), code, f"{key} with {what}", kind)
        same_state(stepped(client), applied, unset, f"{key} after {what}")
    note(f"{investigation['package']}: a refused call leaves {key} as it was")


def check_values(client: Client, packages: list[str]) -> None:
    for investigation in investigations(client, packages):
        demo = investigation["demos"][0]
        open_demo(client, investigation, demo)
        values = client.request("values.list")
        for entry in values:
            check_wrong_types(client, entry)
            check_range(client, entry)
            check_ends(client, entry)
        ranged = sum(1 for entry in values if ranges(entry))
        note(f"{investigation['package']}: {len(values)} values refuse wrong types, {ranged} their ranges' outsides")
        check_camera_values(client, values)
        check_refused_call_changes_nothing(client, investigation, demo, values)


# The state phase.


def check_reopen(client: Client, investigation: Json, demo: str, first: np.ndarray) -> None:
    open_demo(client, investigation, demo)
    same(viewport(client), first, f"{demo} opened twice")
    after = stepped(client)
    open_demo(client, investigation, demo)
    same(stepped(client), after, f"{demo}, {STEPS} frames drawn twice")
    values = client.request("values.list")
    note(f"{investigation['package']}: {demo} opens and draws the same twice")
    found = visible_value(client, investigation, demo, values)
    if found is None:
        note(f"{investigation['package']}: no value of its first {CANDIDATES} changes {demo}'s frame; reopening not checked")
        return
    key, wanted = found
    open_demo(client, investigation, demo)
    client.request("values.set", {"values": {key: wanted}})
    client.request("step", {"frames": 2})
    open_demo(client, investigation, demo)
    same(viewport(client), first, f"{demo} reopened after setting {key}")
    note(f"{investigation['package']}: reopening {demo} forgets {key}")


def check_yaw_wraps(client: Client, investigation: Json, demo: str) -> None:
    frames = []
    for yaw in (180.0, -180.0):
        open_demo(client, investigation, demo)
        client.request("camera.set", {"main": {"yaw": yaw}})
        frames.append(stepped(client))
    same(frames[0], frames[1], f"{demo} at yaw 180 and -180")
    note(f"{investigation['package']}: yaw 180 draws as -180")


def check_switching(client: Client, investigation: Json, others: list[Json], first: np.ndarray) -> None:
    """Every other demonstration, then another investigation's, then the first again: the first frame again."""
    demo = investigation["demos"][0]
    for other in investigation["demos"][1:]:
        open_demo(client, investigation, other)
        client.request("step", {"frames": 1})
    open_demo(client, investigation, demo)
    same(viewport(client), first, f"{demo} after the investigation's other demonstrations")
    if others:
        open_demo(client, others[0], others[0]["demos"][0])
        client.request("step", {"frames": 1})
        open_demo(client, investigation, demo)
        same(viewport(client), first, f"{demo} after {others[0]['package']}")
    note(
        f"{investigation['package']}: {demo} comes back the same after {len(investigation['demos']) - 1} demonstrations"
        + (f" and {others[0]['package']}" if others else "")
    )


def check_state(client: Client, packages: list[str]) -> None:
    every = investigations(client, [])
    for investigation in investigations(client, packages):
        demo = investigation["demos"][0]
        open_demo(client, investigation, demo)
        first = viewport(client)
        check_reopen(client, investigation, demo, first)
        check_yaw_wraps(client, investigation, demo)
        others = [i for i in every if i["package"] != investigation["package"]]
        check_switching(client, investigation, others, first)


# The graph phase.


def check_graph(client: Client, packages: list[str]) -> None:
    for investigation in investigations(client, packages):
        open_demo(client, investigation, investigation["demos"][0])
        graph = client.request("graph")
        if graph.get("errors"):
            fail(f"{investigation['package']}'s graph has errors: {json.dumps(graph['errors'])[:500]}")
        before = viewport(client)
        targets = sorted({f"{edge['to']}.{edge['resource']}" for edge in graph.get("edges", [])})
        for target in targets:
            read = client.request("read", {"target": target, "maxSide": SMALL})
            if max(read["width"], read["height"]) > SMALL:
                fail(f"{target} read {read['width']}x{read['height']}, more than maxSide {SMALL}")
            read_image(read)
        same(viewport(client), before, f"{investigation['package']}'s frame after reading every resource")
        note(f"{investigation['package']}: no graph errors; {len(targets)} resources read, the frame unchanged")


# The protocol phase.


def check_malformed_lines(client: Client) -> None:
    """Lines that are no request: each refused with its code, under the id it named when it named one."""
    lines: list[tuple[str, int, Any]] = [
        ("not json", -32700, None),
        ("[]", -32600, None),
        ("42", -32600, None),
        ('{"jsonrpc": "2.0", "id": {}, "method": "describe"}', -32600, None),
        ('{"jsonrpc": "1.0", "id": 7, "method": "describe"}', -32600, 7),
        ('{"jsonrpc": "2.0", "id": 8}', -32600, 8),
        ('{"jsonrpc": "2.0", "id": "nine", "method": "no.such.method"}', -32601, "nine"),
        ('{"jsonrpc": "2.0", "id": 10, "method": "describe", "params": [1]}', -32602, 10),
    ]
    for line, code, request_id in lines:
        answer = client.raw(line)
        error_of(answer, code, line)
        if answer.get("id") != request_id:
            fail(f"{line} was answered under id {answer.get('id')!r}, not {request_id!r}")
    answer = client.raw('{"jsonrpc": "2.0", "id": "eleven", "method": "describe"}')
    if answer.get("id") != "eleven" or "result" not in answer:
        fail(f"a string id was answered {json.dumps(answer)[:200]}")
    note(f"{len(lines)} malformed lines are refused with their codes and ids; a string id is answered")


def check_notifications(client: Client) -> None:
    """A notification, good or bad, is never answered: the next answer is the next request's."""
    for line in ('{"jsonrpc": "2.0", "method": "describe"}', '{"jsonrpc": "2.0", "method": "no.such.method"}'):
        client.send(line)
    answer = client.raw('{"jsonrpc": "2.0", "id": "after", "method": "describe"}')
    if answer.get("id") != "after":
        fail(f"a notification was answered: {json.dumps(answer)[:200]}")
    note("notifications are not answered")


def bad_params(schema: Json, good: Json) -> list[tuple[str, Json]]:
    """Parameters a method's schema refuses: an unknown one, each required one left out, each typed one of
    another type or `null` (no schema's type includes it), and each bounded number past its bounds; the required
    ones are otherwise `good`'s, so each set has one fault."""
    properties: Json = schema.get("properties", {})
    required: list[str] = schema.get("required", [])
    filled = {name: good.get(name, "x") for name in required}
    bad: list[tuple[str, Json]] = []
    if schema.get("additionalProperties") is False:
        bad.append(("an unknown parameter", {**filled, "noSuchParameter": 1}))
    for name in required:
        bad.append((f"no {name}", {k: v for k, v in filled.items() if k != name}))
    # A schema that needs one (`oneOf`) or some (`anyOf`) of its alternatives refuses none of them.
    if schema.get("oneOf") or schema.get("anyOf"):
        bad.append(("none of its alternatives", filled))
    for name, spec in properties.items():
        kind = spec.get("type")
        if kind is not None:
            bad.append((f"{name} null", {**filled, name: None}))
        if kind in ("integer", "number"):
            bad.append((f"{name} a string", {**filled, name: "not a number"}))
            if "minimum" in spec:
                bad.append((f"{name} below its minimum", {**filled, name: spec["minimum"] - 1}))
            if "maximum" in spec:
                bad.append((f"{name} above its maximum", {**filled, name: spec["maximum"] + 1}))
        elif kind in ("string", "boolean", "object", "array"):
            bad.append((f"{name} of another type", {**filled, name: 1}))
    return bad


def check_method_params(client: Client, investigation: Json) -> None:
    """Every method refuses what its own `describe` schema refuses, with -32602."""
    good: Json = {"package": package_arg(investigation), "values": {}, "id": 1}
    count = 0
    for method in client.request("describe")["methods"]:
        for what, params in bad_params(method["params"], good):
            answer = client.call(method["name"], params)
            error_of(answer, -32602, f"{method['name']} with {what}")
            count += 1
    note(f"{count} parameter sets that break their method's schema are -32602")


def check_protocol(client: Client, packages: list[str]) -> None:
    investigation = investigations(client, packages)[0]
    open_demo(client, investigation, investigation["demos"][0])
    before = viewport(client)
    check_malformed_lines(client)
    check_notifications(client)
    check_method_params(client, investigation)
    same(viewport(client), before, "the frame after the protocol's refusals")
    stepped(client, 1)
    note("the session still draws after every refusal")


CHECKS: dict[str, Callable[[Client, list[str]], None]] = {
    "values": check_values,
    "state": check_state,
    "graph": check_graph,
    "protocol": check_protocol,
}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--binary", type=Path, default=DEFAULT_BINARY)
    parser.add_argument("--package", action="append", default=[], help="an investigation's package (repeatable)")
    parser.add_argument("--phase", action="append", default=[], choices=PHASES)
    parser.add_argument("--all", action="store_true", help="run every phase in order")
    parser.add_argument(
        "--transport",
        choices=TRANSPORTS,
        default="stdio",
        help="speak on stdin/stdout, or start `rpc --listen` and speak on the endpoint its discovery file names",
    )
    options = parser.parse_args()
    if not options.binary.is_file():
        print(f"no {options.binary}; build it with `cargo build --release --locked --offline`", file=sys.stderr)
        return 2
    phases = options.phase or (PHASES if options.all else ["protocol"])
    for phase in phases:
        # Each phase has a session of its own, so one phase's state cannot change the next one's checks.
        client = Client(options.binary, ROOT, transport=options.transport)
        try:
            CHECKS[phase](client, options.package)
            client.check_errors_described()
        except CheckError as error:
            print(f"FAIL {phase}: {error}", file=sys.stderr)
            print(f"stderr: {client.tail()}", file=sys.stderr)
            return 1
        finally:
            client.close()
    print("rpc properties hold")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
