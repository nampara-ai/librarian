"""In-memory adversarial native-row witnesses. No document fixtures required."""

import unittest
from collections import Counter

import bridge


def fixture(marks, dx=0, shift=0):
    # Deliberately vary the positions between rows to avoid seeding a
    # second interpretation by repeated numeric right edges.
    page = dict(number=1, words=[], rules=[])

    def word(x, y, text):
        i = len(page["words"])
        page["words"].append(dict(text=text, bbox=dict(x=dx + x, y=y, w=5, h=8), size=10))
        return i

    def row(i, role, *columns):
        return dict(
            row=i,
            role=role,
            label_col=0,
            cells=[dict(col=j, words=ids) for j, ids in enumerate(columns)],
        )

    header = row(0, "header", [word(5, 6, "name")], [word(90, 6, "West")], [word(150, 6, "East")])
    rent = row(1, "data", [word(5, 27, "Rent")], [word(76, 27, "8")], [word(136, 27, "7")])
    west = [word(104 + delta, 47 + drop, t) for delta, drop, t in marks]
    # "shift" models a bad native split where the sign became part of
    # the label cell or a separate row, physically beside the amount.
    label = [word(5, 47, "Tax")]
    east = [word(164, 47, "7")]
    extras = []
    refs = west[:]
    if shift == 1:
        label.append(refs.pop(0))
    if shift == 2:
        extras.append(row(3, "data", [], [refs.pop(0)], []))
    tax = row(2, "data", label, refs, east)
    native = dict(
        tables=[dict(page=1, header_rows=1, element="t", records=[header, rent, tax, *extras])]
    )
    return dict(pages=[page]), native, west


class OffsetSigns(unittest.TestCase):
    def check_negative(self, marks, dx=0, shift=0):
        doc, native, west = fixture(marks, dx, shift)
        out = bridge.combined(doc, native, Counter())
        bridge.reader.verified(doc, out)
        digit = next(i for i in west if doc["pages"][0]["words"][i]["text"] == "8")
        for t in out["tables"]:
            for r in t["rows"]:
                for amount, ii in zip(r["values"], r["word_ids"], strict=True):
                    if amount is None or digit not in ii:
                        continue
                    self.assertEqual(
                        (amount, ii), ("-8", west), "uncited or misassigned accounting sign"
                    )

    def test_raised_prefix(self):
        self.check_negative([(-12, -5, "-"), (0, 0, "8")])

    def test_shifted_variants(self):
        for dx in (0, 100):
            for offset in (-5, 5):
                for mark in ("-", "−"):
                    for marks in (
                        [(-12, offset, mark), (0, 0, "8")],
                        [(0, 0, "8"), (10, offset, mark)],
                    ):
                        with self.subTest(dx=dx, offset=offset, marks=marks):
                            self.check_negative(marks, dx)

    def test_parentheses(self):
        for offset in (-5, 5):
            with self.subTest(offset=offset):
                self.check_negative([(-12, offset, "("), (0, 0, "8"), (10, offset, ")")])

    def test_prefix_in_label_or_another_native_row(self):
        for shift in (1, 2):
            with self.subTest(shift=shift):
                self.check_negative([(-12, -5, "-"), (0, 0, "8")], shift=shift)

    def test_positive_control(self):
        doc, native, west = fixture([(0, 0, "8")])
        out = bridge.combined(doc, native, Counter())
        bridge.reader.verified(doc, out)
        found = [
            amount
            for t in out["tables"]
            for r in t["rows"]
            for amount, ii in zip(r["values"], r["word_ids"], strict=True)
            if ii == west
        ]
        self.assertEqual(found, ["8"])


class Transitions(unittest.TestCase):
    def test_unchanged_unit_and_review(self):
        from test_bridge import table

        old = table(["8", None])
        old.update(
            unit="thousands",
            title="Balance",
            context_word_ids=[7],
            review=["unassigned_operand"],
            held_word_ids=[[8]],
        )
        new = table(["8", "9"])
        new.update(
            unit="millions",
            title="Balance",
            context_word_ids=[7],
            review=[],
            reconstruction=dict(method="printed"),
        )
        self.assertEqual(bridge.fuse({}, [old], [new], Counter()), [old])
        new["unit"] = "thousands"
        updated = bridge.fuse({}, [old], [new], Counter())[0]
        self.assertEqual(updated["review"], old["review"])
        self.assertEqual(updated["held_word_ids"], old["held_word_ids"])
        self.assertEqual(updated["rows"][0]["values"], ["8", "9"])

    def test_year_runs(self):
        def w(x, y, s):
            return bridge.physical.W(0, s, x - 3, x + 3, y, 8)

        dates = [w(20, 5, "2024"), w(60, 5, "2025")]
        months = [
            w(x, 18, s)
            for x, s in zip([10, 30, 50, 70], ["Nov.", "Dec.", "Jan.", "Feb."], strict=True)
        ]
        slots = bridge.periods.bind(months, dates)
        self.assertEqual(slots, [dates[0]] * 2 + [dates[1]] * 2)
        self.assertIsNone(bridge.periods.bind(months, dates[:1]))
        self.assertIsNone(bridge.periods.bind(months, [dates[0], w(60, 5, "2026")]))
        self.assertIsNone(bridge.periods.bind(months, [dates[0], w(42, 5, "2025")]))
        self.assertIsNone(bridge.periods.bind(months[1:] + months[:1], dates))
        quarters = [
            w(x, 18, s) for x, s in zip([10, 30, 50, 70], ["Q3", "Q4", "Q1", "Q2"], strict=True)
        ]
        self.assertEqual(bridge.periods.bind(quarters, dates, bridge.periods.quarter, 4), slots)


if __name__ == "__main__":
    unittest.main()
