"""The parts of `tools/rpc_properties.py` that do not need a GPU: the values it sets and the parameters it sends.

    python3 -m unittest tools/test_rpc_properties.py
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rpc_properties as p

SCALAR = {"key": "exposure", "type": "f32", "range": [0.0, 4.0], "componentRanges": [], "components": [], "default": [1.0]}
COUNT = {"key": "count", "type": "u32", "range": [1.0, 9.0], "componentRanges": [], "components": [], "default": [3.0]}
CHOICE = {"key": "mode", "type": "u32", "range": [0.0, 2.0], "choices": ["a", "b", "c"], "components": [], "default": [0.0]}
FLAG = {"key": "on", "type": "bool", "range": None, "componentRanges": [], "components": [], "default": None}
VECTOR = {"key": "camera.target", "type": "vec3<f32>", "range": None, "componentRanges": [], "components": ["camera.x", "camera.y", "camera.z"], "default": None}


class GoodValues(unittest.TestCase):
    def test_a_good_value_is_inside_its_range_and_type(self) -> None:
        self.assertEqual(p.good_value(SCALAR), 1.0)
        self.assertEqual(p.good_value(COUNT), 3.0)
        self.assertEqual(p.good_value(CHOICE), "a")
        self.assertIs(p.good_value(FLAG), True)
        self.assertEqual(p.good_value(VECTOR), [0.0, 0.0, 0.0])

    def test_a_read_back_matches_by_number_and_option_index(self) -> None:
        self.assertTrue(p.reads_back(CHOICE, 0, "a"))
        self.assertFalse(p.reads_back(CHOICE, 1, "a"))
        self.assertTrue(p.reads_back(FLAG, True, True))
        self.assertTrue(p.reads_back(FLAG, 1, True))
        self.assertTrue(p.reads_back(VECTOR, [1.0, 2.0, 3.0], [1, 2, 3]))
        self.assertFalse(p.reads_back(VECTOR, [1.0, 2.0], [1, 2, 3]))
        self.assertFalse(p.reads_back(SCALAR, None, 1.0))


class WrongTypes(unittest.TestCase):
    def test_each_wrong_type_is_none_of_the_values_type(self) -> None:
        self.assertIn(None, p.wrong_types(SCALAR))
        self.assertIn([1.0, 1.0], p.wrong_types(SCALAR))
        self.assertIn("no-such-option", p.wrong_types(CHOICE))
        # A vector is refused a single number and an array one longer.
        self.assertIn(1.0, p.wrong_types(VECTOR))
        self.assertIn([1.0] * 4, p.wrong_types(VECTOR))
        for wrong in p.wrong_types(VECTOR):
            self.assertNotEqual(wrong, p.good_value(VECTOR))


class BadParams(unittest.TestCase):
    SCHEMA = {
        "additionalProperties": False,
        "properties": {
            "package": {"type": "string"},
            "width": {"type": "integer", "minimum": 64, "maximum": 8192},
        },
        "required": ["package"],
        "type": "object",
    }

    def test_each_set_breaks_the_schema_once(self) -> None:
        bad = dict(p.bad_params(self.SCHEMA, {"package": "good"}))
        self.assertEqual(bad["an unknown parameter"], {"package": "good", "noSuchParameter": 1})
        self.assertEqual(bad["no package"], {})
        self.assertEqual(bad["width below its minimum"], {"package": "good", "width": 63})
        self.assertEqual(bad["width above its maximum"], {"package": "good", "width": 8193})
        self.assertEqual(bad["width a string"], {"package": "good", "width": "not a number"})
        self.assertEqual(bad["package of another type"], {"package": 1})
        self.assertEqual(bad["width null"], {"package": "good", "width": None})

    def test_a_schema_without_parameters_refuses_only_unknown_ones(self) -> None:
        schema = {"additionalProperties": False, "properties": {}, "type": "object"}
        self.assertEqual(p.bad_params(schema, {}), [("an unknown parameter", {"noSuchParameter": 1})])


if __name__ == "__main__":
    unittest.main()
