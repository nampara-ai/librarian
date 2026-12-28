"""Negative controls for the ruled OCR review scorer. Run with Python unittest."""

import hashlib
import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from blake3 import blake3
from PIL import Image
from ruled_digits import audit, page_counts


def score_field(reference, *, first="", proposal=False, warning=None, prior_digit=False):
    # One marked field and two original witnesses from distinct rows.
    with TemporaryDirectory() as temp:
        root = Path(temp)
        (root / "old").mkdir()
        image = root / "page.png"
        Image.new("L", (10, 30), 255).save(image)
        data = image.read_bytes()
        digest = blake3(data).hexdigest()
        key = [
            {
                "file": image.name,
                "sha256": hashlib.sha256(data).hexdigest(),
                "cells": [[0, 0, 10, 10, reference]],
            }
        ]
        words = [{"text": "7", "confidence": 0.95} for _ in range(2)]
        words.append({"text": first, "confidence": 0.2})
        layout = {
            "source_blake3": digest,
            "pages": [{"width": 10, "height": 30, "words": words}],
            "document": {"elements": []},
        }
        (root / "page.layout.json").write_text(json.dumps(layout))
        cells = []
        for row, indices in enumerate(([2] if first else [], [0], [1])):
            cells.append(
                {
                    "group": 0,
                    "col": 0,
                    "row": row,
                    "words": indices,
                    "rect": [0, row * 10, 10, row * 10 + 10],
                    "ink": [1, row * 10, 9, row * 10 + 10],
                    "attempted": row == 0,
                    "proposal": "7" if row == 0 and proposal else None,
                    "readings": [{"text": "7", "confidence": 0.91}] * 2 if row == 0 else [],
                }
            )
        review = {"width": 10, "height": 30, "source_blake3": digest, "cells": cells}
        glyph = {"rect": [1, 0, 9, 10], "examples": [[1, 0], [2, 0]]}
        matches = [{"cell": 0, "text": "7", "glyphs": [glyph]}]
        if prior_digit:
            review["page_matches"] = matches
        (root / "old/page.json").write_text(json.dumps(review))
        if warning:
            cells[0].update(warning=warning, proposal=None)
        review["page_matches"] = [] if proposal or (prior_digit and warning) else matches
        (root / "page.json").write_text(json.dumps(review))
        return audit(key, root, root, root / "old", root)


class ReviewControls(unittest.TestCase):
    def test_filling_empty_field_preserves_nonblank_denominator(self):
        counts = score_field("")
        self.assertEqual(counts["preview_exact"], 0)
        self.assertEqual(counts["regressed_nonblank"], 0)
        for flag in ("regressed", "filled_blank", "wrong"):
            self.assertEqual(counts[flag], 1)
        nonblank = score_field("8", first="8")
        self.assertEqual((nonblank["regressed_nonblank"], nonblank["preview_exact"]), (1, 0))

    def test_missing_first_pass_can_hide_sign_loss_on_either_path(self):
        for reference in ("-7", "−7", "(7)", "+7", "\u20137", "\u20147"):
            for proposal in (False, True):
                with self.subTest(reference=reference, proposal=proposal):
                    counts = score_field(reference, proposal=proposal)
                    self.assertEqual(counts["signed_changes"], 0)
                    self.assertEqual(counts["sign_losses"], int(not proposal))
                    self.assertEqual(counts["sign_changes"], int(not proposal))
                    self.assertEqual(counts["preview_sign_losses"], 1)
                    self.assertEqual(counts["preview_sign_changes"], 1)
                    self.assertEqual(counts["preview_exact"], 0)

    def test_warning_cost_and_restoration_are_scored_from_the_surviving_text(self):
        same = score_field("7", prior_digit=True)
        self.assertEqual((same["pages_with_gain"], same["preview_delta"]), (0, 0))
        self.assertEqual(same["pages_above_original"], 1)
        digit = score_field("7", prior_digit=True, warning="raised_digit")
        self.assertEqual((digit["prior_preview_exact"], digit["preview_delta"]), (1, -1))
        lost = score_field("7", proposal=True, warning="raised_digit")
        self.assertEqual((lost["withdrawn_right"], lost["preview_exact"]), (1, 0))
        saved = score_field("8", first="8", proposal=True, warning="faint_mark")
        self.assertEqual((saved["withdrawn_wrong"], saved["preview_exact"]), (1, 1))
        guarded = score_field("8", first="8", prior_digit=True, warning="raised_digit")
        self.assertEqual((guarded["withdrawn_digit_wrong"], guarded["preview_exact"]), (1, 1))
        with self.assertRaises(ValueError):
            score_field("7", warning="raised_digit")
        with self.assertRaises(ValueError):
            score_field("7", proposal=True, warning="unknown")

    def test_unmarked_proposal_cannot_count_a_warned_peer(self):
        page = {"words": [{"text": "2,458", "confidence": 0.91}] * 3}
        cells = [
            dict(row=i, group=0, col=1, attempted=False, words=[i], proposal=None, readings=[])
            for i in range(3)
        ]
        cells.append(
            dict(
                row=3,
                group=0,
                col=1,
                attempted=True,
                words=[],
                proposal="1,234",
                readings=[{"text": "1,234"}] * 2,
            )
        )
        page_counts([], page, cells, [], None)
        cells[1]["warning"] = "raised_digit"
        with self.assertRaisesRegex(ValueError, "column support"):
            page_counts([], page, cells, [], None)

    def test_intersection_requires_an_actual_offer_in_each_arm(self):
        from ruled_views import shared_candidates

        def review(value, matches):
            cell = dict(rect=[0, 0, 10, 10], attempted=True, proposal=value)
            return {"cells": [cell], "page_matches": matches}

        key = {"cells": [[0, 0, 10, 10, "7"]]}
        first = review("7", [])
        for other in [review("8", []), review(None, [{"cell": 0, "held": "confidence"}])]:
            self.assertEqual(shared_candidates(key, first, other)["withheld_useful"], 1)
        same = review(None, [{"cell": 0, "text": "7"}])
        self.assertEqual(shared_candidates(key, first, same)["shared_useful"], 1)
        empty = shared_candidates(key, review(None, []), same)
        self.assertEqual((empty["all_shared"], empty["extra_calls_if_rechecked"]), (0, 0))

    def test_tiff_slots_preserve_empty_pages_and_reject_crossings(self):
        from ruled_isolation import remap

        page = "1\t{}\t0\t0\t0\t0\t0\t0\t384\t48\t-1\t\n"
        word = "5\t2\t1\t1\t1\t1\t16\t10\t20\t29\t92\t54"
        tsv = "level\tpage_num\trest\n" + page.format(1) + page.format(2)
        self.assertTrue(remap(tsv + word, 2).endswith("\t16\t58\t20\t29\t92\t54"))
        for bad in (
            tsv + word.replace("29", "39"),
            tsv + word.replace("5\t2", "5\t1"),
            tsv.replace(page.format(1), ""),
        ):
            with self.assertRaises(ValueError):
                remap(bad, 2)
        with self.assertRaises(ValueError):
            remap(tsv + word, 3)

    def test_detected_punctuation_can_block_a_bare_consensus(self):
        lost = score_field("7", proposal=True, warning="unaccounted_mark")
        self.assertEqual((lost["unaccounted_mark"], lost["preview_delta"]), (1, -1))


if __name__ == "__main__":
    unittest.main()
