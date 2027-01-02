"""Small invariant tests without benchmark or client data."""

import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from PIL import Image, ImageDraw

if __package__:
    from . import capture, decision, meridian, review, stock_layout
else:
    import capture
    import decision
    import review
    import stock_layout

    import meridian


def token(i, text, x=20, y=10):
    return dict(id=i, text=text, box=[x, y, x + 10, y + 10])


def sample():
    return dict(
        number=1,
        words=[token(0, "6l"), token(1, "6l")],
        status="read",
        blocks=[dict(role="text", text="6l\n6l", word_ids=[0, 1])],
        events=[
            dict(
                word_id=1,
                original="6l",
                proposed="61",
                box=[20, 10, 30, 20],
                action="suggest",
                reason="typed",
            )
        ],
        anomalies=[],
    )


class EngineTests(unittest.TestCase):
    def test_verified_blank_requires_white(self):
        for color, result in [("white", "blank"), ("black", "uncertain"), ("red", "uncertain")]:
            with patch.object(capture, "tess", side_effect=AssertionError):
                self.assertEqual(
                    capture.acquire(Image.new("RGB", (32, 32), color), [], "image", "eng")[0],
                    result,
                )

    def test_second_attempt_and_visible_ink(self):
        im = Image.new("RGB", (64, 64), "white")
        ImageDraw.Draw(im).rectangle((23, 14, 26, 19), fill="black")
        with patch.object(capture, "tess", side_effect=[[], [token(0, "A")]]) as reader:
            status, words, route = capture.acquire(im, [], "image", "eng")
            self.assertEqual(
                (reader.call_count, status, len(words), route["selected_psm"]), (2, "read", 1, 6)
            )
        with patch.object(capture, "tess", return_value=[]):
            self.assertEqual(capture.acquire(im, [], "image", "eng")[0], "uncertain")
        with patch.object(capture, "tess", side_effect=FileNotFoundError):
            self.assertEqual(capture.acquire(im, [], "image", "eng")[0], "failed")

    def test_opaque_paint_and_reverse_print(self):
        im = Image.new("RGB", (60, 24), "black")
        ImageDraw.Draw(im).line((42, 6, 42, 16), fill="white", width=2)
        route = {}
        words = [
            dict(id=0, box=[0, 0, 18, 23], text="bad"),
            dict(id=1, box=[34, 3, 52, 19], text="I"),
        ]
        result = capture.visible_tokens(im, words, route, 100)
        self.assertEqual([(w["id"], w["text"]) for w in result], [(0, "I")])
        self.assertEqual(route, {"excluded_paint": [[0, 100, 18, 123]]})

    def test_strip_overlap_has_one_owner(self):
        im = Image.new("RGB", (200, 400), "white")
        ImageDraw.Draw(im).rectangle((50, 96, 60, 101), outline="black")

        def reader(crop, psm, lang, timeout=None):
            inverse = capture.ImageOps.invert(crop.convert("L"))
            box = inverse.getbbox()
            return [dict(text="A", box=list(box), line="0")] if box else []

        with patch.object(capture, "tess", side_effect=reader):
            route = dict(attempts=[])
            words = capture.strips(im, "eng", route)
            self.assertEqual([a["box"] for a in words], [[50, 96, 61, 102]])
            self.assertEqual(len(route["attempts"]), 4)

    def test_timeout_preserves_some_coverage(self):
        import subprocess

        im = Image.new("RGB", (200, 400), "white")
        ImageDraw.Draw(im).rectangle((20, 10, 30, 20), outline="black")
        errors = [subprocess.TimeoutExpired("tesseract", 1)] * 2
        with patch.object(
            capture, "tess", side_effect=errors + [[dict(token(0, "Text"), line="0")], [], [], []]
        ):
            status, words, route = capture.acquire(im, [], "scan", "eng")
            self.assertEqual(
                (status, len(words), route["selected_psm"]), ("uncertain", 1, "strips")
            )

    def test_footer_cannot_certify_scan(self):
        im = Image.new("RGB", (160, 160), "white")
        for i in range(15):
            ImageDraw.Draw(im).line((0, 5 + 8 * i, 159, 5 + 8 * i), fill="black")
        with patch.object(capture, "tess", return_value=[token(0, "ix", 70, 142)]) as reader:
            status, words, route = capture.acquire(im, [], "scan", "eng")
            self.assertEqual((reader.call_count, status, len(words)), (2, "uncertain", 1))
            self.assertTrue(route["needs_coverage_review"])

    def test_lane_outlier_and_identifier(self):
        words = []
        for i, value in enumerate(["47", "54", "6l", "72", "82"]):
            words += [token(i * 2, "Topic", 2, 15 * i), token(i * 2 + 1, value, 120, 15 * i)]
        (suspect,) = decision.suspects(words)
        self.assertEqual((suspect["context"], suspect["proposed"]), ("numeric_lane", "61"))
        evidence = dict(optical=[dict(text="61")] * 5, second="61")
        self.assertEqual(decision.decision(suspect, evidence)[0], "review")
        words[4]["text"] = "Code"
        (identifier,) = decision.suspects(words)
        self.assertEqual(decision.decision(identifier, evidence)[0], "preserve")
        words[4]["text"] = "Quantity"
        (measure,) = decision.suspects(words)
        self.assertEqual(decision.decision(measure, evidence)[0], "suggest")
        evidence["second"] = "6l"
        self.assertEqual(decision.decision(measure, evidence)[0], "review")
        events = decision.investigate(words, Image.new("RGB", (160, 160)), None, 0)
        self.assertEqual(events[0]["reason"], "crop_budget")

    def test_adjacent_physical_pages_and_reading_order(self):
        a, b, c = sample(), sample(), sample()
        a["words"] = [token(0, "open"), token(1, "done.")]
        a["blocks"][0]["word_ids"] = [1, 0]
        b.update(number=2, words=[], blocks=[], status="blank")
        c.update(number=3)
        self.assertEqual(decision.continuity([a, b, c])[0]["status"], "blank")
        c["number"] = 4
        self.assertEqual(decision.continuity([a, b, c]), [])
        self.assertEqual(meridian.page_numbers("1,3-5,4", 6), [1, 3, 4, 5])
        with self.assertRaises(ValueError):
            meridian.page_numbers("0", 6)

    def test_review_is_local_reversible_and_bound_to_print(self):
        page = sample()
        self.assertEqual(meridian.edition([page], {"1.1": "accept"}), "6l\n61\n")
        self.assertEqual(meridian.edition([page], {}), "6l\n6l\n")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            image = root / "page-1.png"
            Image.new("RGB", (50, 50), "white").save(image)
            page.update(image=image.name, image_sha256=capture.digest(image))
            src = root / "document.json"
            src.write_text(json.dumps(dict(pages=[page])))
            dec = root / "decisions.json"
            dec.write_text(
                json.dumps(dict(document_sha256=capture.digest(src), choices={"1.1": "accept"}))
            )
            meridian.apply_review(root, dec)
            self.assertEqual(next(root.glob("edition-*/reading.md")).read_text(), "6l\n61\n")
            image.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "print changed"):
                meridian.apply_review(root, dec)
            src.write_text(json.dumps(dict(pages=[page], changed=True)))
            with self.assertRaisesRegex(ValueError, "another reading"):
                meridian.apply_review(root, dec)

    def test_escaping_and_stock_geometry(self):
        page = sample()
        page["events"][0]["original"] = "<script>test()</script>"
        html = review.render(dict(pages=[page]), "0" * 64)
        self.assertIn("&lt;script&gt;", html)
        self.assertNotIn("<script>test()", html)
        im = Image.new("RGB", (100, 100))
        with self.assertRaises(ValueError):
            stock_layout.import_page(dict(width=100, height=50, words=[]), im)

    def test_real_open_failure_has_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "broken.pdf"
            bad.write_bytes(b"empty")
            out = Path(tmp) / "result"
            import argparse

            opt = argparse.Namespace(
                input=bad,
                out=out,
                layout=None,
                trusted_native=False,
                dpi=144,
                model=None,
                crops=0,
                lang="eng",
                pages=None,
            )
            self.assertEqual(meridian.run(opt), 2)
            self.assertEqual(
                json.loads((out / "document.json").read_text())["status"], "open_failed"
            )


if __name__ == "__main__":
    unittest.main()
