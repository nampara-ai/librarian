"""Independent lookup controls with registered proposals over in-memory PDF word layouts."""

import sys
import unittest
from collections import Counter
from copy import deepcopy
from pathlib import Path

import fitz
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "forensic_witness"))
import cash  # noqa: E402
import omissions  # noqa: E402
import ownership  # noqa: E402

ledger = cash.ledger


def example(mode):
    """Exact column/row memberships are part of the input to these lookup tests."""
    with fitz.open() as source:
        page = source.new_page(width=710, height=430)
        tokens = []

        def put(x, y, text):
            n = len(tokens)
            page.insert_text((x, y), text, fontsize=10)
            tokens.extend(text.split())
            return list(range(n, len(tokens)))

        def part(name, x, y, years, scale, amounts, shared=None):
            positions = [x + d for d in (144, 216, 288)]
            if shared:
                ctx, head = shared["context_word_ids"], shared["header_word_ids"]
            else:
                ctx = put(x, y, scale)
                head = [
                    [put(col - 10, y + 16, yr)] for col, yr in zip(positions, years, strict=True)
                ]
            rows = []
            for j, (label, values) in enumerate(amounts):
                top = y + 40 + j * 17
                caption = put(x, top, label)
                ids = [put(col - 7, top, v) for col, v in zip(positions, values, strict=True)]
                rows.append(
                    dict(
                        label=label,
                        label_word_ids=caption,
                        prefix="",
                        ordinal_word_ids=[],
                        values=values,
                        formats=["amount"] * 3,
                        word_ids=ids,
                    )
                )
            return dict(
                id=name,
                title=scale,
                unit=scale,
                context_word_ids=ctx,
                page=1,
                header_page=1,
                positions=positions,
                columns=[[y] for y in years],
                header_word_ids=head,
                held_word_ids=[],
                review=[],
                rows=rows,
            )

        yrs = ["2018", "2017", "2016"]
        left = part(
            "alpha",
            24,
            30,
            yrs,
            "in millions",
            [("Cash", ["201", "101", "86"]), ("Tax", ["9", "6", "15"])],
        )
        offset, top = (380, 30) if mode == "parallel" else (24, 160)
        shared = mode == "shared"
        right = part(
            "beta",
            offset,
            top,
            yrs if shared else ["2014", "2013", "2012"],
            "in millions" if shared else "in thousands",
            [("Rent", ["59", "63", "71"]), ("Interest", ["16", "8", "21"])],
            left if shared else None,
        )
        put(24, 340, "Footnote 3. Earlier portfolio figures in billions were rescaled.")
        pdf = source.tobytes(no_new_id=True)
    with fitz.open(stream=pdf, filetype="pdf") as source:
        words = [
            dict(text=t, bbox=dict(x=x, y=y, w=r - x, h=b - y), origin="native", size=10)
            for x, y, r, b, t, *_ in source[0].get_text("words")
        ]
    if [w["text"] for w in words] != tokens:
        raise ValueError("Unexpected PDF word grouping")
    layout = dict(
        source_blake3=blake3(pdf).hexdigest(),
        pages=[dict(number=1, width=710, height=430, rules=[], words=words)],
    )
    h = blake3(ledger.wire(layout)).hexdigest()
    report = dict(
        source_blake3=layout["source_blake3"],
        layout_blake3=h,
        tables=[left, right],
        withheld=[],
        limits=[],
    )
    return layout, report


class Ownership(unittest.TestCase):
    def checked(self, layout, report):
        baseline = cash.index(layout, report, report["layout_blake3"])
        idx = omissions.audit(baseline, layout["pages"], Counter())
        orig = deepcopy((layout, report, idx))
        out = ownership.protect(layout, report, idx, Counter())
        self.assertEqual(orig, (layout, report, idx))
        return out

    def test_real_headers_and_unrelated_footnote(self):
        for case in ("shared", "parallel", "stacked"):
            with self.subTest(case):
                layout, rep = example(case)
                result = self.checked(layout, rep)
                for table in rep["tables"]:
                    for r in table["rows"]:
                        hit = ledger.lookup(result, r["label"])
                        self.assertEqual([c["value"] for c in hit["row"]["cells"]], r["values"])
                        self.assertEqual(
                            [c["year"] for c in hit["row"]["cells"]],
                            [path[0] for path in table["columns"]],
                        )
                        self.assertEqual(
                            hit["scope"]["context_word_ids"], table["context_word_ids"]
                        )

    def test_horizontal_unit_transfer(self):
        for reverse in (False, True):
            with self.subTest(reverse=reverse):
                layout, rep = example("parallel")
                donor, local = rep["tables"][::-1] if reverse else rep["tables"]
                for k in ("title", "unit", "context_word_ids"):
                    local[k] = donor[k]
                out = self.checked(layout, rep)
                for r in local["rows"]:
                    with self.assertRaises(ValueError):
                        ledger.lookup(out, r["label"])
                for r in donor["rows"]:
                    self.assertEqual(len(ledger.lookup(out, r["label"])["row"]["cells"]), 3)
                self.assertIn(
                    "parallel_scale_conflict", out["tables"][local["id"]]["ownership_review"]
                )

    def test_transfer_after_other_table_disappears(self):
        for transfer in ("heading", "unit"):
            with self.subTest(transfer):
                layout, rep = example("stacked")
                donor, local = rep["tables"]
                for k in (
                    ("columns", "header_word_ids")
                    if transfer == "heading"
                    else ("unit", "title", "context_word_ids")
                ):
                    local[k] = donor[k]
                rep["tables"] = [local]
                idx = self.checked(layout, rep)
                for label in ("Rent", "Interest"):
                    with self.assertRaises(ValueError):
                        ledger.lookup(idx, label)
                self.assertTrue(idx["tables"]["beta"]["ownership_review"])


if __name__ == "__main__":
    unittest.main()
