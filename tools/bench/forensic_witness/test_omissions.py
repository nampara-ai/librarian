"""Small stand-alone layout tests for the optional read gate."""

import unittest
from collections import Counter
from copy import deepcopy

import omissions


def example():
    def word(x, y, text):
        return dict(text=text, bbox=dict(x=x - 5, y=y - 5, w=10, h=10), size=10)

    words = [
        word(100, 10, "2025"),
        word(160, 10, "2024"),
        word(220, 10, "2023"),
        word(10, 28, "Cost"),
        word(100, 28, "1.01"),
        word(160, 28, "(2.02)"),
        word(220, 28, "3.03"),
    ]
    cells = [dict(column=0, words=[4], review=[])]
    row = dict(
        table="t",
        page=1,
        label="Cost",
        address="a",
        label_words=[3],
        ordinal_words=[],
        local_heading_words=[],
        cells=cells,
    )
    table = dict(
        header_page=1,
        columns=[[str(y)] for y in (2025, 2024, 2023)],
        header_word_ids=[[[i]] for i in range(3)],
    )
    idx = dict(source_blake3="s", layout_blake3="l", rows=[row], tables=dict(t=table))
    return idx, [dict(number=1, words=words)]


class ReadGate(unittest.TestCase):
    def setUp(self):
        self.idx, self.pages = example()
        self.words = self.pages[0]["words"]

    def check(self):
        before = deepcopy(self.idx)
        out = omissions.audit(self.idx, self.pages, Counter())
        self.assertEqual(self.idx, before)
        return out

    def test_partial(self):
        out = self.check()
        self.assertEqual(out["rows"][0]["unclaimed"], [(1, 5), (2, 6)])
        self.assertEqual(len(out["rows"][0]["cells"]), 1)
        with self.assertRaises(ValueError):
            omissions.ledger.lookup(out, "Cost", row_address="a")
        self.assertEqual(omissions.audit(out, self.pages, Counter()), out)

    def test_absence(self):
        for mark in ("", "-", "\u2014", "$", "..."):
            self.words[5]["text"] = self.words[6]["text"] = mark
            self.assertEqual(self.check(), self.idx)

    def test_neighbor(self):
        self.words[5]["bbox"]["y"] += 10
        self.words[6]["bbox"]["y"] += 10
        self.assertEqual(self.check(), self.idx)

    def test_outside(self):
        self.words[5]["bbox"]["x"] += 150
        self.words[6]["bbox"]["x"] += 150
        self.assertEqual(self.check(), self.idx)

    def test_middle(self):
        self.idx["rows"][0]["cells"].append(dict(column=2, words=[6], review=[]))
        self.assertEqual(self.check()["rows"][0]["unclaimed"], [(1, 5)])

    def test_years_required(self):
        self.words[0]["text"] = "2012"
        self.assertEqual(self.check(), self.idx)

    def test_no_release_of_other_holds(self):
        self.idx["rows"][0]["cells"][0]["review"] = ["context_text"]
        self.assertEqual(
            self.check()["rows"][0]["cells"][0]["review"], ["context_text", "unclaimed_amount"]
        )


if __name__ == "__main__":
    unittest.main()
