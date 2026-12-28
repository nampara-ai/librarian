"""In-memory arbitration guards. All coordinates refer to fabricated rows."""

import unittest
from collections import Counter
from copy import deepcopy

import election


def fixture(*, offset=None, loss=False):
    p = dict(number=1, words=[], rules=[])
    cols = [dict(col=0, path=[], header_cells=[])]
    records = []

    def word(text, x, y, w=10):
        p["words"].append(dict(text=text, bbox=dict(x=x, y=y, w=w, h=9), size=10))
        return len(p["words"]) - 1

    def cell(col, ids):
        return dict(
            col=col,
            words=ids,
            text=" ".join(p["words"][i]["text"] for i in ids),
            bbox=dict(x=100 * col, y=0, w=100, h=18),
        )

    header = [cell(0, [word("Account", 7, 10, 45)])]
    for j, year in enumerate(("2024", "2023"), 1):
        cols.append(dict(col=j, path=[year], header_cells=[[0, j]]))
        header.append(cell(j, [word(year, j * 100 + 46, 10, 20)]))
    records.append(dict(role="header", row=0, label_col=None, figures=[], cells=header))
    # Continuous physical rails bound each currency field. A raised sign
    # may appear on its own baseline in records. The rectangle decides.
    for x in (0, 100, 200, 300):
        p["rules"].append(dict(x=x, y=0, w=0.5, h=180))
    for y in (0, 30, 60, 90, 120, 150, 180):
        p["rules"].append(dict(x=0, y=y, w=300, h=0.5))
    for r, label in enumerate(("Rent", "Payroll", "Interest", "Fuel", "Water"), 1):
        y = r * 30 + 10
        stub = []
        if loss and r == 3:
            word("Less", 8, y, 18)
        stub.append(word(label, 33, y, 48))
        a = word("24", 151, y)
        b = word("16", 251, y)
        if r == 3 and offset is not None:
            minus = word("-", 122, y + offset, 4)
            # A native orphan record with no label carries the sign.
            records.append(
                dict(
                    role="data",
                    row=30,
                    label_col=None,
                    figures=[],
                    cells=[cell(1, [minus])],
                )
            )
        records.append(
            dict(
                row=r,
                label_col=0,
                role="data",
                figures=[],
                cells=[cell(0, stub), cell(1, [a]), cell(2, [b])],
            )
        )
    t = dict(
        page=1,
        element="r",
        columns=cols,
        records=records,
        review=[],
        header_source="layout",
    )
    return p, [t]


def run(page, native, base=None):
    out, _ = election.choose(page, base or [], native, Counter())
    election.reader.verified(dict(pages=[page]), dict(tables=out))
    return [r for t in out for r in t["rows"]]


class Probes(unittest.TestCase):
    def test_clean(self):
        rows = run(*fixture())
        self.assertEqual(len(rows), 5)
        self.assertEqual(rows[2]["values"], ["24", "16"])

    def test_mark_escaping_baseline(self):
        for delta in (-5, 5):
            with self.subTest(delta=delta):
                for row in run(*fixture(offset=delta)):
                    if row["label"] == "Interest":
                        self.assertIn(row["values"][0], (None, "-24"))

    def test_dropped_qualifier(self):
        for row in run(*fixture(loss=True)):
            if row["label"].endswith("Interest"):
                self.assertTrue(row["values"][0] is None or row["label"] == "Less Interest")

    def test_incomplete_first_body_row(self):
        p, native = fixture()
        native[0]["records"][1]["cells"][1]["words"] = []
        migrated, _ = election.choose(p, [], native, Counter())
        for table in migrated:
            self.assertEqual(table["columns"], [["2024"], ["2023"]])

    def test_whole_token_crossing(self):
        p, native = fixture()
        for rec in native[0]["records"][1:]:
            w = p["words"][rec["cells"][1]["words"][0]]
            w["bbox"]["x"] = 201 if rec["row"] == 3 else 186
        for row in run(p, native):
            if row["label"] == "Interest":
                self.assertIsNone(row["values"][0])

    def test_fallback_border_decides(self):
        from recheck import audit

        for x, expected in [(188, ["-24", "16"]), (215, ["24", "-16"]), (199, [None, None])]:
            page, native = fixture()
            base, _ = election.choose(page, [], native, Counter())
            original = deepcopy(base)
            page["words"].append(dict(text="-", bbox=dict(x=x, y=95, w=4, h=9), size=10))
            result, changed = audit(page, base, Counter())
            self.assertTrue(changed)
            self.assertEqual(result[0]["rows"][2]["values"], expected)
            self.assertEqual(base, original)

    def test_no_divider_holds_floating_sign(self):
        from recheck import audit

        page, native = fixture()
        base, _ = election.choose(page, [], native, Counter())
        page["rules"] = []
        page["words"].append(dict(text="-", bbox=dict(x=122, y=95, w=4, h=9), size=10))
        result, changed = audit(page, base, Counter())
        self.assertTrue(changed)
        self.assertIsNone(result[0]["rows"][2]["values"][0])
        self.assertIn("ambiguous_sign", result[0]["review"])

    def test_held_sign(self):
        p, native = fixture()
        previous, _ = election.choose(p, [], native, Counter())
        base = deepcopy(previous)
        t = base[0]
        t.pop("election")
        t["id"] = "old"
        r = t["rows"][2]
        t["held_word_ids"] = [r["word_ids"][0]]
        r["values"][0] = r["formats"][0] = None
        r["word_ids"][0] = []
        t["review"] = ["ambiguous_sign", "unassigned_operand"]
        for row in run(p, native, base):
            if row["label"] == "Interest":
                self.assertIsNone(row["values"][0])


if __name__ == "__main__":
    unittest.main()
