"""Independent native-text PDF controls for ambiguous years and marked amounts."""

import sys
import unittest
from collections import Counter
from pathlib import Path

import fitz

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_receipts import census_trial as trial  # noqa: E402
from forensic_receipts import pipeline
from forensic_recovery11 import heading  # noqa: E402


def run(
    edition="total",
    n=3,
    scale=1,
    marker=False,
    note="* Includes handling charges.",
    pair=False,
    at=4,
    payload_only=False,
):
    years = [2019 - j for j in range(n)]
    middle = [2015, 2007, 1991, 1988, 1923][:n]
    title = "Freight expense"
    if edition == "regular":
        middle = [2005 - j for j in range(n)]
    if edition == "period":
        title = "Selected fiscal years"
    labels = [
        "Delivery fees",
        "Rail freight",
        "Warehousing",
        "Transit insurance",
        "Rental",
        "Fuel",
        "Storage charges",
        "Postal services",
    ]
    labels.insert(at, title)
    with fitz.open() as doc:
        for second in range(1 + int(pair)):
            width = 230 + n * 91
            page = doc.new_page(width=width, height=430)

            def put(x, y, s, align=False, page=page):
                if s:
                    page.insert_text((x - width_of(s) if align else x, y), s, fontsize=10 * scale)

            def width_of(s):
                return fitz.get_text_length(s, fontsize=10 * scale)

            put(40, 26, ("East" if second else "West") + " Depot Operating Charges")
            put(40, 45, "In millions")
            cols = [240 + 91 * j for j in range(n)]
            for x, yr in zip(cols, years, strict=True):
                put(x, 75, str(yr), True)
            totals = [0] * n
            final = (
                labels + ["Total charges"]
                if edition in ("total", "error", "standalone")
                else labels
            )
            for i, label in enumerate(final):
                y = 75 + (i + 1) * 21 * scale
                put(40, y, label)
                for j, x in enumerate(cols):
                    v = 350 + 12 * i - j * 33 + second * 250
                    if i == at and not second:
                        v = middle[j] if not marker else -(133 + j * 27)
                    if i == len(labels):
                        v = totals[j] + int(edition == "error" and j == 0)
                    totals[j] += v
                    txt = str(v) if v >= 0 else f"({-v})"
                    if marker and not second and i == at and j == n - 1:
                        txt += "*"
                    put(x, y, txt, True)
                if edition == "standalone" and i == at:
                    totals = [0] * n
            if not second and marker and note:
                put(40, 395, note)
        payload = doc.tobytes(no_new_id=True)
        if payload_only:
            return payload
        with fitz.open(stream=payload, filetype="pdf") as pdf:
            pages = []
            for i, p in enumerate(pdf, 1):
                words = [
                    dict(
                        text=s,
                        bbox=dict(x=x, y=y, w=r - x, h=b - y),
                        size=10 * scale,
                        font="Helvetica",
                        origin="native",
                    )
                    for x, y, r, b, s, *_ in p.get_text("words")
                ]
                pages.append(
                    dict(number=i, width=p.rect.width, height=p.rect.height, rules=[], words=words)
                )
    doc = dict(pages=pages, source_blake3=trial.blake3(payload).hexdigest())
    h = trial.blake3(trial.ledger.wire(doc)).hexdigest()
    rep = trial.direct(doc, h)
    return doc, rep, h


def observed(doc, rep, h):
    original = heading.ledger.digest([doc, rep])
    counts = Counter()
    idx, _ = heading.select(doc, rep, h, counts, pipeline.select)
    if heading.ledger.digest([doc, rep]) != original:
        raise ValueError("Input changed")
    return idx, counts


class PrintedControls(unittest.TestCase):
    def test_aggregate(self):
        for width, at, scale in [(3, 4, 1.0), (4, 3, 0.9), (5, 5, 1.1)]:
            with self.subTest(columns=width):
                doc, rep, h = run(n=width, at=at, scale=scale)
                self.assertEqual(len(rep["tables"]), 2)
                idx, s = observed(doc, rep, h)
                self.assertEqual(s["aggregate_verified_period_split"], 1)
                self.assertEqual(len(idx["rows"]), 10)
                for i, r in enumerate(idx["rows"]):
                    cells = pipeline.lookup(idx, r["label"])["row"]["cells"]
                    self.assertEqual(
                        [c["year"] for c in cells], [str(2019 - j) for j in range(width)]
                    )
                    if i == at:
                        self.assertEqual(
                            [c["value"] for c in cells],
                            ["2015", "2007", "1991", "1988", "1923"][:width],
                        )
                self.assertEqual(s["cells"], 10 * width)

    def test_refusal_and_true_year_controls(self):
        for edition in ("error", "standalone", "uncertain", "period", "regular"):
            with self.subTest(edition=edition):
                doc, rep, h = run(edition)
                self.assertEqual(len(rep["tables"]), 2)
                baseline = pipeline.select(doc, rep, h, Counter())[0]
                idx, s = observed(doc, rep, h)
                self.assertEqual(idx, baseline)
                self.assertEqual(s["aggregate_verified_period_split"], 0)
                if edition == "period":
                    row = pipeline.lookup(idx, "Postal services")["row"]
                    self.assertEqual([v["year"] for v in row["cells"]], ["2015", "2007", "1991"])
                else:
                    with self.assertRaises(ValueError):
                        pipeline.lookup(idx, "Postal services")

    def test_both_readings_of_one_page(self):
        # Identical source bytes. Both an account and a historical break are
        # possible without totals. Expose exactly which counterfactual fails.
        doc, rep, h = run("uncertain")
        idx, _ = observed(doc, rep, h)
        proposal = heading.revise(doc, rep, Counter(), hypothesis=True)
        hypothetical = pipeline.select(doc, proposal, h, Counter())[0]
        with self.assertRaises(ValueError):
            pipeline.lookup(idx, "Freight expense")
        self.assertEqual(len(pipeline.lookup(hypothetical, "Freight expense")["row"]["cells"]), 3)
        for r in hypothetical["rows"][5:]:
            self.assertEqual([c["year"] for c in r["cells"]], ["2019", "2018", "2017"])
            self.assertNotEqual([c["year"] for c in r["cells"]], ["2015", "2007", "1991"])
            with self.assertRaises(ValueError):
                pipeline.lookup(idx, r["label"])

    def test_anchored_footnote(self):
        for width in (3, 4, 5):
            with self.subTest(columns=width):
                doc, rep, h = run("marked", n=width, pair=True, marker=True)
                idx, s = observed(doc, rep, h)
                self.assertEqual(s["confirmed_note_row"], 1)
                self.assertEqual(idx["layout_blake3"], h)
                with self.assertRaises(ValueError):
                    pipeline.lookup(idx, "Freight expense")
                row = next(
                    r for r in idx["rows"] if r["label"] == "Freight expense" and r["page"] == 1
                )
                out = pipeline.lookup(idx, row["label"], row_address=row["address"])
                proof = out["scope"]["footnote_evidence"]
                self.assertEqual(proof["address"], row["address"])
                self.assertNotEqual(proof["derived_layout"], h)
                for j, c in enumerate(row["cells"]):
                    self.assertEqual(c["value"], str(-(133 + j * 27)))
                self.assertEqual(proof["index"], row["cells"][-1]["words"][0])
                words = doc["pages"][0]["words"]
                self.assertEqual(words[proof["index"]]["text"], proof["numeric"] + proof["marker"])
                self.assertEqual(words[proof["note"][0]]["text"], proof["marker"])

    def test_reject_unproved_marks(self):
        for note in (
            "",
            "** Duplicate mark.",
            "* In thousands.",
            "* Incorrect total.",
            "* Amount is 12.",
            "*",
        ):
            with self.subTest(note=note):
                doc, rep, h = run("marked", pair=True, marker=True, note=note)
                idx, s = observed(doc, rep, h)
                self.assertEqual(s["confirmed_note_row"], 0)
                self.assertEqual(idx, pipeline.select(doc, rep, h, Counter())[0])
                with self.assertRaises(ValueError):
                    pipeline.lookup(idx, "Freight expense")

    def test_do_not_borrow_amount(self):
        for k in ("context", "unknown_source", "different_account", "reread"):
            with self.subTest(change=k):
                doc, rep, h = run("marked", pair=True, marker=True)
                if k == "context":
                    rep["tables"][1]["unit"] = "in dollars"
                elif k == "different_account":
                    w = next(w for w in doc["pages"][1]["words"] if w["text"] == "Freight")
                    w["text"] = "General"
                    h = trial.blake3(trial.ledger.wire(doc)).hexdigest()
                    rep = trial.direct(doc, h)
                else:
                    if k == "unknown_source":
                        doc["pages"][0]["words"][-1]["origin"] = "ocr"
                    else:
                        doc["pages"][0]["words"][-1]["reread"] = True
                self.assertIsNone(heading.note_view(doc, rep))


if __name__ == "__main__":
    unittest.main()
