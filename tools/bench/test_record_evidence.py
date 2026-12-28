"""A cell used by an existing financial figure stays under its ownership."""

import copy
import unittest

from record_evidence import combine
from test_record_observations import sample


class TestOwnership(unittest.TestCase):
    def test_immutable_and_once(self):
        t = sample(["1.000", "-2.50", "3.004", "3.900"])
        for r, figures in zip(
            t["records"],
            [
                [{"col": 1, "parts": [1], "decimal": "1.00"}],
                [{"col": 1, "parts": [1], "decimal": "2.50"}],
                [{"col": 2, "parts": [1, 2], "decimal": "8.00"}],
                [],
            ],
            strict=True,
        ):
            r["figures"] = figures
        data = dict(schema="librarian-records-v1", source_blake3="x", layout_blake3="y", tables=[t])
        prior = copy.deepcopy(data)
        result = combine(data)
        self.assertEqual(prior, result["report"])
        self.assertEqual(result["agreements"], 1)
        self.assertEqual([o["decimal"] for o in result["additional_observations"]], ["3.900"])
        self.assertEqual(
            [o["reason"] for o in result["held"]], ["value_conflict", "part_of_other_figure"]
        )
        data["tables"].append(t)
        with self.assertRaises(ValueError):
            combine(data)


if __name__ == "__main__":
    unittest.main()
