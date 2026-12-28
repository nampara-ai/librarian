"""Source/meaning invariants for a private statement export."""

import copy
import unittest

from physical import parse
from reader import project, verified


def page(number, rows, title="West accounts", columns=("2024", "2025")):
    words = []

    def add(x, y, t):
        words.append(dict(text=t, bbox=dict(x=x, y=y, w=len(t) * 4, h=8), size=10))

    add(4, 12, title)
    for x, col in zip((100, 150), columns, strict=False):
        add(x, 32, col)
    for i, (label, a, b) in enumerate(rows):
        for x, t in [(4, label), (100, a), (150, b)]:
            if t:
                add(x, 52 + 18 * i, t)
    return dict(number=number, words=words, rules=[])


DATA = [("Fuel", "9", "10"), ("Rent", "8", "7"), ("Total", "17", "17")]


class Evidence(unittest.TestCase):
    def test_detached_dash(self):
        d = dict(pages=[page(1, [DATA[0], ("Fees", "-", "12"), *DATA[1:]])])
        z = project(d)
        verified(d, z)
        self.assertIn("unassigned_operand", z["tables"][0]["review"])
        self.assertNotIn("-12", str([row["values"] for row in z["tables"][0]["rows"]]))
        self.assertFalse(any(c["status"] == "match" for c in z["checks"]))

    def test_punctuation_cannot_seed_a_column(self):
        q = page(1, DATA)
        for y in [52, 70]:
            q["words"].append(dict(text="-", bbox=dict(x=114, y=y, w=3, h=8), size=10))
        d = dict(pages=[q])
        z = project(d)
        verified(d, z)
        (t,) = z["tables"]
        self.assertEqual(t["columns"], [["2024"], ["2025"]])
        self.assertEqual(
            [r["values"] for r in t["rows"]], [["-9", "10"], ["-8", "7"], ["17", "17"]]
        )
        self.assertEqual(len(t["rows"][0]["word_ids"][0]), 2)

    def test_ambiguous_unruled_suffix(self):
        q = page(1, DATA)
        for y in [52, 70, 88]:
            q["words"].append(dict(text="-", bbox=dict(x=122, y=y, w=3, h=8), size=10))
        d = dict(pages=[q])
        z = project(d)
        verified(d, z)
        for t in z["tables"]:
            self.assertIn("ambiguous_sign", t["review"])
            for r in t["rows"]:
                self.assertIsNone(r["values"][0])

    def test_missing_operand(self):
        d = dict(pages=[page(1, [DATA[0], ("Other", "2003", "2012"), *DATA[1:]])])
        z = project(d)
        self.assertFalse(any(c["status"] == "match" for c in z["checks"]))

    def test_accounting_notation(self):
        for raw, value in (("71,203-", "-71203"), ("(7.90)", "-7.90"), ("0.002%", "0.002")):
            self.assertEqual(parse(raw)[0], value)
        for raw in ("--", "......", "(**)", "…"):
            self.assertEqual(parse(raw), (None, None))
        for raw in ("(12-)", "--12", "-12-", "7.23.4", "1,20", "0981-23"):
            self.assertIsNone(parse(raw))

    def test_hold_paths_and_verify_separately(self):
        for cols in [(), ("East", "East")]:
            d = dict(pages=[page(1, DATA, columns=cols), page(2, DATA)])
            z = project(d, complete_paths=True)
            verified(d, z)
            self.assertEqual([t["page"] for t in z["withheld"]], [1])
            self.assertEqual([t["page"] for t in z["tables"]], [2])
            self.assertTrue(all(c["kind"] != "repeat" for c in z["checks"]))
            z["withheld"][0]["rows"][0]["values"][0] = "123456"
            with self.assertRaises(ValueError):
                verified(d, z)

    def test_scope(self):
        for p in ("USD thousands", ""):
            d = dict(pages=[page(1, DATA, p), page(2, DATA, p)])
            self.assertFalse(any(c["kind"] == "repeat" for c in project(d)["checks"]))
        d = dict(pages=[page(1, DATA), page(17, DATA, "West accounts (continued)", ())])
        self.assertNotIn("carried_header", project(d)["tables"][1]["review"])

    def test_account_codes(self):
        d = dict(pages=[page(1, DATA), page(2, DATA)])
        for p, prefix in zip(d["pages"], ["101", "901"], strict=True):
            p["words"][3]["bbox"]["x"] = 25
            p["words"].append(dict(text=prefix, bbox=dict(x=3, y=52, w=12, h=8), size=10))
        repeats = [c for c in project(d)["checks"] if c["kind"] == "repeat"]
        self.assertEqual(len(repeats), 4)

    def test_source(self):
        d = dict(pages=[page(1, [("Expenses", "10%", "8%"), *DATA])])
        d["pages"][0]["words"][1]["reread"] = True
        z = project(d)
        verified(d, z)
        self.assertIn("reread_support", z["tables"][0]["review"])
        for key, value in (
            ("label", "Someone else"),
            ("label_word_ids", [-1]),
            ("formats", ["amount", "percent"]),
        ):
            changed = copy.deepcopy(z)
            changed["tables"][0]["rows"][0][key] = value
            with self.assertRaises(ValueError):
                verified(d, changed)


if __name__ == "__main__":
    unittest.main()
