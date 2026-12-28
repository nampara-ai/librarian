"""Development controls for review diagnostics. No publisher inputs."""

import json
import unittest
from copy import deepcopy
from decimal import Decimal

from arithmetic import check


def table(headers, *lines):
    return {
        "columns": [[h] if isinstance(h, str) else h for h in headers],
        "rows": [
            {"label": name, "values": list(values), "formats": ["amount"] * len(values)}
            for name, *values in lines
        ],
    }


def grid():
    return table(
        ["Charges", "Credits", "Total"],
        ("Rental", "1100.00", "-75.05", "1024.95"),
        ("Storage", "100.00", "-50.00", "50.00"),
        ("Total", "1200.00", "-125.05", "1074.95"),
    )


class Arithmetic(unittest.TestCase):
    def test_one_wrong_cell_two_directions_and_signs(self):
        base = grid()
        self.assertEqual([e["status"] for e in check(base)], ["match"] * 6)
        for row in range(3):
            for col in range(3):
                for delta in (-1, 1):
                    case = deepcopy(base)
                    line = case["rows"][row]["values"]
                    line[col] = str(Decimal(line[col]) + delta)
                    before = json.dumps(case)
                    events = [e for e in check(case) if e["status"] == "conflict"]
                    self.assertEqual(before, json.dumps(case))
                    self.assertEqual({e["axis"] for e in events}, {"row", "column"})
                    self.assertEqual(len(events), 2)
                    for event in events:
                        self.assertEqual(event["intersection"], [row, col])
                        self.assertNotIn(event["witness"], event["cells"])

    def test_balanced_errors_can_evade_both_axes(self):
        case = grid()
        # Transfer ten units between the first two lines and reverse in credits.
        case["rows"][0]["values"][:2] = ["1090.00", "-65.05"]
        case["rows"][1]["values"][:2] = ["110.00", "-60.00"]
        self.assertEqual([e["status"] for e in check(case)], ["match"] * 6)

    def test_false_alarm_if_printer_excludes_two_offsetting_memo_lines(self):
        # Real total covers rental and storage. Two separate annotations cancel
        # in one period. Without the note the displayed relationship is ambiguous.
        case = table(
            ["April", "May"],
            ("Rental", "50", "50"),
            ("Storage", "20", "30"),
            ("Delivery", "5", "20"),
            ("Rebate", "-5", "-10"),
            ("Total", "70", "80"),
        )
        self.assertEqual([e["status"] for e in check(case)], ["match", "conflict"])
        # A zero-only companion term supplies no positive evidence.
        case["rows"][2]["values"][0] = case["rows"][3]["values"][0] = "0"
        self.assertEqual(check(case)[1]["reason"], "unobserved_term")

    def test_holdout_and_missing_votes(self):
        case = table(
            ["A", "B", "C"],
            ("Rent", "2", "2", "4"),
            ("Fuel", "3", "3", "2"),
            ("Total", "5", "5", "9"),
        )
        self.assertEqual(check(case)[2]["reason"], "insufficient_peers")
        case["columns"][1] = []
        self.assertEqual(check(case)[1]["reason"], "ambiguous_owner")
        case["rows"][0]["values"][0] = None
        self.assertEqual(check(case)[0]["reason"], "missing_or_invalid")
        self.assertEqual(check(case)[2]["support"], 0)
        case["columns"][1] = [None]
        case["rows"][1]["label"] = None
        self.assertEqual(check(case), [])

    def test_exact_identity_rounding_and_scale(self):
        case = table(
            ["2024", "2025", "2026"],
            ("Total assets", "1000000000000000000000000000000.00", "51", "55"),
            ("Total liabilities", "1000000000000000000000000000003.50", "32", "32"),
            ("Total shareholders’ equity", "-3.52", "18", "23"),
        )
        events = check(case)
        self.assertEqual([e["status"] for e in events], ["conflict", "ambiguous", "match"])
        self.assertEqual(events[0]["residual"], "-0.02")
        self.assertEqual(events[0]["rounding_bound"], "0.015")
        self.assertEqual(events[1]["reason"], "compatible_with_rounding")
        case["rows"][0]["formats"] = ["£", "amount", "percent"]
        case["rows"][1]["formats"] = ["€", None, "amount"]
        self.assertTrue(all(e["reason"] == "unknown_or_nonadditive_unit" for e in check(case)))
        case["unit"] = "US dollars in thousands and millions"
        for row in case["rows"]:
            del row["formats"]
        self.assertTrue(all(e["status"] == "ambiguous" for e in check(case)))

    def test_disjoint_groups_and_rollforward(self):
        case = table(
            [
                [year, h]
                for year in ("2022", "2023")
                for h in ("Opening balance", "Movement", "Closing balance")
            ],
            ("West", "10", "-5", "5", "15", "3", "18"),
            ("East", "22", "-2", "20", "19", "-8", "17"),
        )
        errors = [e for e in check(case) if e["status"] == "conflict"]
        self.assertEqual(len(errors), 1)
        self.assertEqual(errors[0]["cells"], [[1, 5], [1, 3], [1, 4]])
        self.assertEqual(errors[0]["residual"], "-6")
        self.assertEqual(errors[0]["witness"], [0, 5])


if __name__ == "__main__":
    unittest.main()
