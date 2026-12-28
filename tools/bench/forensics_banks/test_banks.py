"""Artificial controls for strict counts and diagnostics."""

import unittest
from decimal import Decimal

from banks import SOURCE, score


class Ownership(unittest.TestCase):
    def test_ambiguity_sign_context_format_and_numeric_precision(self):
        truth = {
            ("East", "Debt"): ("amount", Decimal("10")),
            ("West", "Debt"): ("amount", Decimal("20")),
            ("East", "Return"): ("percent", Decimal("-8.4")),
            ("West", "Return"): ("percent", Decimal("1.4")),
            ("East", "Cash"): ("amount", Decimal("11")),
        }
        rows = [
            {
                "label": " EAST ",
                "values": ["10", "10", "8.4", "11"],
                "formats": ["amount", "amount", "percent", "amount"],
                "word_ids": [[0], [1], [2], [3]],
            },
            {
                "label": "West",
                "values": ["20.00", None, "1.4", None],
                "formats": ["amount", None, "amount", None],
                "word_ids": [[4], [], [5], []],
            },
        ]
        table = {
            "page": 8,
            "columns": [["Debt"], ["Debt"], ["Return"], ["Other", "Cash"]],
            "rows": rows,
        }
        obj = {"layout_blake3": "a" * 64, "source_blake3": SOURCE, "tables": [table]}
        measured = score(truth, obj)
        counts = measured["strict"]
        self.assertEqual(counts["multiple"], 1)
        self.assertEqual(counts["exact"], 1)
        self.assertEqual(counts["wrong"], 2)
        self.assertEqual(counts["format_mismatch"], 1)
        self.assertEqual(counts["opposite_sign"], 1)
        self.assertEqual(counts["unassigned"], 1)
        self.assertEqual(counts["exact_with_printed_scale"], 0)
        self.assertEqual(counts["exact_with_distinct_word_ids"], 1)
        self.assertEqual(measured["coverage"]["outside"], 1)
        self.assertEqual(measured["diagnostic_multisets"]["signed_value_and_format"], 3)
        rows[1]["word_ids"][0] = [1]
        self.assertEqual(score(truth, obj)["strict"]["exact_with_distinct_word_ids"], 0)
        obj["source_blake3"] = "b" * 64
        with self.assertRaises(ValueError):
            score(truth, obj)


if __name__ == "__main__":
    unittest.main()
