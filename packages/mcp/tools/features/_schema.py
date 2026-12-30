"""The input schema subset used by standalone tools. RPC validates session arguments."""

import math

from ..mcp_utils import Object


def validate(value: object, schema: Object, key: str) -> None:
    if "oneOf" in schema:
        # Retain each alternative's field errors when none matches.
        failures = []
        for option in schema["oneOf"]:
            try:
                validate(value, option, key)
            except ValueError as exc:
                failures.append(str(exc))
        matches = len(schema["oneOf"]) - len(failures)
        if not matches:
            raise ValueError(" or ".join(failures))
        if matches > 1:
            raise ValueError(f"Ambiguous value for {key}")
    kind = schema.get("type")
    if kind is None:
        if "oneOf" not in schema and "enum" not in schema:
            raise ValueError(f"Missing schema type for {key}")
    elif kind == "object" and isinstance(value, dict):
        for name in schema.get("required", []):
            if name not in value:
                raise ValueError(f"Missing {key}.{name}")
        for name, field in value.items():
            child = schema.get("properties", {}).get(name, schema.get("additionalProperties", True))
            if child is False:
                raise ValueError(f"Unknown {key}.{name}")
            if isinstance(child, dict):
                validate(field, child, f"{key}.{name}")
    elif kind == "array" and isinstance(value, list):
        if len(value) < schema.get("minItems", 0):
            raise ValueError(f"Too few items in array {key}")
        for i, item in enumerate(value):
            validate(item, schema["items"], f"{key}[{i}]")
    elif kind == "string" and isinstance(value, str):
        if len(value) < schema.get("minLength", 0):
            raise ValueError(f"String too short for {key}")
    elif (kind in ("integer", "number") and type(value) is int) or (
        kind == "number" and isinstance(value, float) and math.isfinite(value)
    ):
        if value < schema.get("minimum", value) or value > schema.get("maximum", value):
            raise ValueError(f"{key} out of range")
    elif kind != "boolean" or not isinstance(value, bool):
        raise ValueError(f"Expected {kind} for {key}")
    if "enum" in schema and value not in schema["enum"]:
        raise ValueError(f"Unknown choice for {key}")
