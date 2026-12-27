"""Synthetic checks for the private aggregate SoMark diagnostic."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from score import tables_to_html
from score_somark import compare, features, summarize


def pair(a, b):
    return compare(features(a, tables_to_html), features(b, tables_to_html))


class AggregateTests(unittest.TestCase):
    def test_second_table_counts(self):
        page = ("# Fee\n\n| Fee | Cost |\n|:--|--:|\n| Lien | $12.00 |\n\n"
                "# Court\n\n<table><tr><th colspan='2'>Fees</th></tr>"
                "<tr><td>Fee</td><td>34</td></tr></table>")
        score = pair(page, page.replace("34", "14"))
        self.assertEqual(score["numbers"], (2, 2, 1))
        self.assertEqual(score["table_rows"], (4, 4, 3))
        self.assertEqual(score["table_cells"], (7, 7, 6))
        self.assertEqual(score["headings"], (2, 2, 2))
        self.assertLess(score["text_similarity"], 1)

    def test_span_and_column_errors(self):
        page = "<table><tr><td></td><td colspan='2'>２５</td></tr></table>"
        for pred in [page.replace("<td></td>", ""), page.replace("colspan='2'", "")]:
            score = pair(page, pred)
            self.assertEqual(score["table_cells"], (1, 1, 1))
            self.assertEqual(score["table_rows"], (1, 1, 0))

    def test_multisets_stay_on_their_pages(self):
        pages = [pair("# Filing\n\n12 12", "# Filing\n# Filing\n\n12"),
                 pair("# Filing\n\n12", "12 12")]
        summary = summarize(pages)
        self.assertEqual(summary["headings"]["f1"], 0.5)
        self.assertEqual(summary["numbers"]["f1"], 2 / 3)
        self.assertIsNone(summary["table_cells"]["f1"])

    def test_extra_table_penalty(self):
        score = pair("Plain", "| Amount |\n|---|\n| 5 |")
        self.assertEqual(score["table_pages"], (0, 1, 0))
        self.assertEqual(score["table_cells"], (0, 2, 0))


if __name__ == "__main__":
    unittest.main()
