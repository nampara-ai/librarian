"""Contract checks for read-only review routing and aggregate dispositions."""

import unittest
from copy import deepcopy

from record_geometry import route
from record_neighbors.compare import compare


def cell(col, x, text):
    return {"col": col, "text": text, "bbox": {"x": x - 5, "w": 10}}


def row(index, role, cells, *claims):
    return {
        "role": role,
        "row": index,
        "label_col": 0,
        "cells": cells,
        "figures": [{"col": col} for col in claims],
    }


def fixture(name, page):
    return {
        "element": name,
        "page": page,
        "review": [],
        "columns": [
            {
                "col": col,
                "path": ["Balance", leaf],
                "header_cells": [[0, 1], [1, col]],
            }
            for col, leaf in enumerate(["Jan", "Feb"], start=1)
        ],
        "records": [
            row(0, "header", [cell(1, 150, "Balance")]),
            row(1, "header", [cell(1, 100, "Jan"), cell(2, 200, "Feb")]),
            row(2, "data", [cell(0, 5, "Rent"), cell(1, 100, "(10)"), cell(2, 200, "12")], 1, 2),
        ],
    }


class ReviewTests(unittest.TestCase):
    def test_page_boundaries_and_input_retention(self):
        tables = [fixture("a", 1), fixture("b", 1), fixture("c", 2)]
        tables[1]["review"].append("check")
        copy = deepcopy(tables)
        first, second, last = list(route(tables))
        self.assertEqual(tables, copy)
        self.assertEqual(first["hold_reasons"], ["page_warning"])
        self.assertEqual(second["hold_reasons"], ["page_warning"])
        self.assertEqual(last["hold_reasons"], [])

    def test_heading_positions_and_ownership(self):
        t = fixture("a", 1)
        t["records"][0]["cells"][0]["bbox"]["x"] = 400
        self.assertIn("parent_outside_group", next(route([t]))["hold_reasons"])
        t = fixture("a", 1)
        t["records"][1]["cells"][1]["bbox"]["x"] = 100
        self.assertIn("leaf_outside_lane", next(route([t]))["hold_reasons"])
        t = fixture("a", 1)
        t["columns"][1]["header_cells"][-1] = [1, 1]
        reasons = next(route([t]))["hold_reasons"]
        self.assertIn("shared_heading", reasons)
        self.assertIn("unverified_path", reasons)

    def test_no_auto_precision_and_corrupt_accounting(self):
        counts = dict(targets=4, exact=1, incomplete=1, omitted=1, wrong_owner=1, wrong_value=0)
        counts["emitted_figures"] = 3
        groups = {
            "no_warning_on_page": {"exact": 1, "emitted_figures": 1},
            "sibling_only": {"wrong_owner": 1, "emitted_figures": 1},
            "has_warning": {"incomplete": 1, "emitted_figures": 1},
        }
        result = compare(counts, groups)
        self.assertEqual(result["page_hold"]["precision"], 1)
        self.assertEqual(result["table_hold"]["precision"], 0.5)
        self.assertEqual(result["additional_review"]["wrong_owner"], 1)
        empty = compare(counts, {"has_warning": counts})
        self.assertIsNone(empty["table_hold"]["precision"])
        for k in ("flag_duplicate", "flag_mixed_amount", "untraced_figures", "omitted", "targets"):
            with self.subTest(k=k), self.assertRaises(ValueError):
                compare({**counts, k: counts.get(k, 0) + 1}, groups)


if __name__ == "__main__":
    unittest.main()
