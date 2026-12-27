"""Run python3 -m unittest test_compare_layouts from this directory."""

from collections import Counter
from copy import deepcopy
import json
import unittest

from compare_layouts import compare
from compare_exhibits import report, tally


def fixture(values=("SecretLabel", "25", "25")):
    cells = [dict(row=0, col=i, text=s, words=[i]) for i, s in enumerate(values)]
    table = dict(page=1, role="table", cells=cells, rows=1, cols=len(values))
    page = dict(number=1, width=200, height=100)
    stats = dict(
        unassigned_words=0,
        duplicated_words=0,
        chars_in=3,
        chars_out=3,
        hyphens_removed=0,
    )
    doc = dict(
        schema="librarian-layout-v2",
        format="pdf",
        pages=[page],
        elements=[table],
        stats=stats,
    )
    words = [dict(text=v, bbox=dict(x=i)) for i, v in enumerate(values)]
    return dict(
        source_blake3="a" * 64, document=doc, pages=[dict(number=1, words=words)]
    )


class Review(unittest.TestCase):
    def setUp(self):
        self.a = fixture()
        self.b = deepcopy(self.a)
        self.cells = self.b["document"]["elements"][0]["cells"]

    def page(self):
        return compare(self.a, self.b)["pages"][0]

    def test_agreement_has_no_clearance(self):
        self.assertEqual(self.page()["status"], "agreement_unverified")
        self.cells[0]["text"] = "Secret Label"
        self.assertEqual(self.page()["status"], "agreement_unverified")
        self.b["document"]["elements"].clear()
        self.assertEqual(self.page()["status"], "human_review")
        self.a["document"]["elements"].clear()
        self.assertEqual(self.page()["status"], "unassessed")

    def test_conflicting_identity_or_anchors(self):
        for key in ("b" * 64, "", None):
            with self.assertRaises((ValueError, TypeError)):
                compare(self.a, dict(self.b, source_blake3=key))
        self.cells.append(deepcopy(self.cells[0]))
        with self.assertRaises(ValueError):
            self.page()

    def test_placement_of_duplicate_values(self):
        self.cells[1]["words"], self.cells[2]["words"] = [2], [1]
        self.assertEqual(self.page()["counts"], dict(placement=2, numeric=2))
        self.b["pages"][0]["words"][0]["bbox"]["x"] = 19
        self.assertFalse(self.page()["shared_word_index"])
        self.assertEqual(self.page()["status"], "agreement_unverified")

    def test_money_redaction_and_boundaries(self):
        self.cells[1]["text"] = "2 5"
        self.cells[2]["text"] = "(97584.62)"
        page = self.page()
        self.assertEqual(page["counts"], dict(numeric=2, text=1))
        for secret in ["SecretLabel", "97584", "a" * 64]:
            self.assertNotIn(secret, json.dumps(page))

    def test_pages_and_spans(self):
        self.cells.pop()
        self.cells[1]["colspan"] = 2
        self.assertEqual(self.page()["counts"], dict(absent=1, numeric=2, span=1))
        self.b["document"]["pages"].append(dict(number=2, width=80, height=300))
        with self.assertRaises(ValueError):
            self.page()
        self.a["document"]["pages"] = deepcopy(self.b["document"]["pages"])
        self.assertEqual(compare(self.a, self.b)["pages"][1]["status"], "unassessed")
        self.b["document"]["pages"][0]["height"] = 1000
        with self.assertRaises(ValueError):
            self.page()

    def test_false_alerts_and_shared_failures(self):
        c = Counter()
        t = [["SecretLabel", "25", "25"]]
        bad = fixture(("SecretLabel", "26", "25"))
        for left, right in [(self.a, self.b), (self.a, bad), (bad, self.a), (bad, bad)]:
            tally(c, left, right, t)
        out = report(c)
        self.assertEqual(out["shared_missed_numeric_error"], 1)
        self.assertEqual(
            out["base_numeric_error"],
            dict(
                flagged_wrong=1,
                missed_wrong=1,
                false_alert=1,
                quiet_correct=1,
                recall=0.5,
            ),
        )
        self.assertEqual(out["either_numeric_error"]["recall"], 2 / 3)


if __name__ == "__main__":
    unittest.main()
