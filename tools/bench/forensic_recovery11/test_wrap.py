"""Synthetic adverse controls for the additive dot-leader review gate."""

import unittest
from copy import deepcopy

import wrap11 as gate


def sample(scale=1):
    data = [
        ("Cost", 20, 22, 10),
        ("of", 45, 10, 10),
        ("equipment", 58, 50, 10),
        ("Leases", 20, 28, 21),
        ("..............", 51, 64, 21),
        ("79", 145, 13, 21),
        ("81", 175, 13, 21),
    ]
    words = [
        dict(
            text=t,
            size=10 * scale,
            origin="native",
            bbox=dict(x=x * scale, y=y * scale, w=w * scale, h=10 * scale),
        )
        for t, x, w, y in data
    ]
    doc = dict(source_blake3="test", pages=[dict(number=1, words=words)])
    idx = dict(
        source_blake3="test",
        layout_blake3="synthetic",
        rows=[],
        tables={},
        unassigned_rows=[dict(page=1, label_words=[3, 4], groups=[[5], [6]])],
        unresolved_accounts={"leases": [[1, [3, 4]]]},
    )
    return doc, idx


class AliasTests(unittest.TestCase):
    def test_scale_and_collision(self):
        lookup = gate.absent.census.lookup
        for scale in (0.6, 1, 2):
            with self.subTest(scale=scale):
                doc, idx = sample(scale)
                original = deepcopy(idx)
                trial = gate.augment(doc, idx)
                self.assertEqual(idx, original)
                self.assertEqual(trial["rows"], [])
                self.assertEqual(trial["tables"], {})
                self.assertIs(trial, gate.augment(doc, trial))
                self.assertEqual(trial["continuation_aliases"][0]["label_words"], [0, 1, 2, 3, 4])
                for label in ("Leases", "Cost of equipment Leases"):
                    row = dict(
                        label=label, table="other", address="elsewhere", cells=[dict(review=[])]
                    )
                    view = dict(trial, rows=[row], tables={"other": {}})
                    with self.assertRaises(ValueError):
                        lookup(view, label)
                    self.assertEqual(lookup(view, label, row_address="elsewhere")["row"], row)

    def test_separate_headers_and_invalid_geometry(self):
        for i, field, value in (
            (2, "text", "equipment:"),
            (2, "origin", "ocr"),
            (1, "text", "102"),
            (0, "text", "As of"),
            (4, "text", "foo"),
            (0, "size", 13),
            (0, "x", 10),
            (2, "w", 25),
            (3, "w", 5),
            (3, "y", 26),
        ):
            with self.subTest(index=i, field=field, value=value):
                doc, idx = sample()
                word = doc["pages"][0]["words"][i]
                target = word["bbox"] if field in word["bbox"] else word
                target[field] = value
                self.assertIs(gate.augment(doc, idx), idx)

    def test_prior_word_already_owned(self):
        doc, idx = sample()
        idx["rows"].append(dict(page=1, label_words=[0], ordinal_words=[], cells=[]))
        self.assertIs(gate.augment(doc, idx), idx)

    def test_internal_period(self):
        def check(
            label="Fuel inventory as of year end", leader="......", amount="44", n=2, shift=0
        ):
            data = []
            for i in range(n):
                data.extend(
                    [
                        ("Accounts", 10, 18 + i * 12, 42),
                        ("33", 150, 18 + i * 12, 10),
                        ("55", 210, 18 + i * 12, 10),
                    ]
                )
            start = len(data)
            data.extend(
                [
                    (label.split(" ", 1)[0], 10, 42, 25),
                    (label.split(" ", 1)[1], 38, 42, 79),
                    (leader, 120, 42, 8),
                    ("33", 150 + shift, 42, 10),
                    (amount, 210, 42, 10),
                ]
            )
            words = [
                dict(text=t, size=10, origin="native", bbox=dict(x=x, y=y, w=width, h=10))
                for t, x, y, width in data
            ]
            doc = dict(source_blake3="test", pages=[dict(number=1, words=words)])
            flags = [
                dict(page=1, label_words=[i], groups=[[i + 1], [i + 2]]) for i in range(0, start, 3)
            ]
            view = gate.augment(doc, dict(rows=[], tables={}, unassigned_rows=flags))
            return view.get("qualified_locations", [])

        self.assertEqual(
            check(), [dict(page=1, label_words=[6, 7, 8], groups=[[9], [10]], support=[0, 1])]
        )
        for test in [
            dict(label="Fiscal year"),
            dict(label="Inventory as of March 2015"),
            dict(label="Inventory as of closing"),
            dict(label="Energy costs"),
            dict(leader=""),
            dict(amount="2025"),
            dict(n=1),
            dict(shift=30),
        ]:
            with self.subTest(**test):
                self.assertEqual(check(**test), [])

    def test_source_mismatch(self):
        doc, idx = sample()
        idx["source_blake3"] = "different"
        with self.assertRaises(ValueError):
            gate.augment(doc, idx)


if __name__ == "__main__":
    unittest.main()
