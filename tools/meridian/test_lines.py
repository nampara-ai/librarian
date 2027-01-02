"""Invariants for real-valued optical evidence, with no model downloads."""

import json
import os
import tempfile
import unittest
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

if __package__:
    from .lines import bgr, decode
else:
    from lines import bgr, decode


class RecognitionTests(unittest.TestCase):
    def test_repeat_and_blank_order(self):
        labels = np.array([0, 1, 1, 0, 1, 2, 0])
        evidence = decode(np.eye(3, dtype=np.float32)[labels], ["", "A", "B"])
        self.assertEqual(evidence["text"], "AAB")
        self.assertEqual(evidence["steps"][0][2:], [1, 3])
        self.assertEqual(evidence["floor"], 1.0)
        self.assertEqual(decode(np.eye(3)[[0]], ["", "A", "B"])["text"], "")
        with self.assertRaises(ValueError):
            decode(np.eye(2), ["", "A", "B"])

    def test_geometry_and_channel_order(self):
        im = Image.new("RGB", (80, 40), (255, 128, 0))
        data = bgr(im)
        self.assertEqual(data.shape, (3, 48, 96))
        self.assertAlmostEqual(float(data[0, 0, 0]), -1.0)
        self.assertAlmostEqual(float(data[2, 0, 0]), 1.0)

    def test_no_fabrication(self):
        try:
            if __package__:
                from .selection import features, pick
            else:
                from selection import features, pick
        except ModuleNotFoundError:
            self.skipTest("RapidFuzz unavailable")
        reads = [dict(text="", confidence=1.0), dict(text="real", confidence=0.2)]
        n = features(reads).shape[1]
        self.assertEqual(pick(reads, [0.0] * n), 1)
        self.assertIsNone(pick([reads[0], reads[0]], [0.0] * n))

    def test_no_hidden_color_in_views(self):
        if __package__:
            from .lines import view
        else:
            from lines import view

        image = Image.new("RGBA", (40, 20), (255, 255, 255, 255))
        image.paste((0, 0, 0, 0), (7, 4, 29, 14))
        for name in ("original", "edge", "contrast"):
            self.assertTrue(np.all(bgr(view(image, name)) == 1))
        self.assertTrue(np.all(bgr(image) == 1))

    def test_nonfinite_and_failed_candidates(self):
        try:
            if __package__:
                from .selection import check_policy, pick, read_status
            else:
                from selection import check_policy, pick, read_status
        except ModuleNotFoundError:
            self.skipTest("RapidFuzz unavailable")
        bad = [
            dict(text="erroneous", confidence=1.0, error="failure"),
            dict(text="unusable", confidence=float("nan")),
            dict(text="unconfirmed", confidence=0.9, unresolved=True),
        ]
        self.assertIsNone(pick(bad, [0.0] * 30))
        self.assertEqual(read_status(bad, None), "unresolved")
        self.assertEqual(read_status(bad[:2], None), "failed")
        good = dict(text="current", confidence=0.63)
        self.assertEqual(pick([*bad, good], [0.0] * 35), 3)
        for weights in (None, [0.0] * 19, [float("nan")] * 20, [[0.0]] * 20):
            with self.assertRaises(ValueError):
                check_policy(dict(experts=["small"], weights=weights))

    def test_sequence_retry_distinguishes_unresolved_and_empty(self):
        if __package__:
            from .sequence import resolve_item
        else:
            from sequence import resolve_item

        raw = ("", float("nan"))
        recovered = resolve_item(raw, lambda: ("legible", 0.9), "ar", "ar")
        self.assertTrue(recovered["retried"])
        self.assertEqual(recovered["text"], "legible")
        unresolved = resolve_item(raw, lambda: raw, "ar", "ar")
        self.assertTrue(unresolved["unresolved"])
        self.assertFalse(unresolved["error"])
        self.assertEqual(unresolved["confidence"], 0.0)
        ctc = resolve_item(raw, lambda: raw, "ctc", "ctc")
        self.assertTrue(ctc["error"])
        empty = resolve_item(("", 0.0), lambda: self.fail("unexpected retry"), "ctc", "ctc")
        self.assertNotIn("retried", empty)
        self.assertFalse(empty["error"])

    def test_cropped_inputs_keep_order_and_atomic_output(self):
        if __package__:
            from .recognize import blocks, new_output
        else:
            from recognize import blocks, new_output
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "crop.png"
            Image.new("RGB", (16, 9), "white").save(path)
            bad = root / "invalid.png"
            bad.write_bytes(b"an unreadable crop")
            block = next(blocks([path, bad, path]))
            self.assertEqual(len(block), 3)
            self.assertIsNone(block[1][0])
            self.assertTrue(block[1][2])
            self.assertEqual(block[0][1], block[2][1])
            self.assertNotEqual(block[0][1], block[1][1])
            out = root / "results"
            with self.assertRaises(RuntimeError):
                with new_output(out) as stream:
                    stream.write("partial")
                    raise RuntimeError("interrupted inference")
            self.assertFalse(out.exists())
            with new_output(out) as stream:
                stream.write("complete")
            self.assertEqual(out.read_text(), "complete")

    def test_metadata_mismatch_and_legacy_cache(self):
        try:
            if __package__:
                from .assets import expected_recipe
                from .selection import rows_for
            else:
                from assets import expected_recipe
                from selection import rows_for
        except ModuleNotFoundError:
            self.skipTest("RapidFuzz unavailable")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "wide.jsonl"
            item = dict(sha256="0" * 64, text="input", confidence=0.8)
            path.write_text(json.dumps(item))
            self.assertEqual(rows_for(root, ["wide"])[0][0], item)
            path.write_text(json.dumps(dict(item, recipe=expected_recipe("small"))))
            with self.assertRaises(ValueError):
                rows_for(root, ["wide"])

    @unittest.skipUnless(os.getenv("MERIDIAN_TEST_ENGINES"), "Set path to local OCR assets")
    def test_real_reader_reuse_and_selection_order(self):
        if __package__:
            from .word import Committee
        else:
            from word import Committee
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "policy.json"
            path.write_text(json.dumps(dict(experts=["tiny"], weights=[0.0] * 20)))
            reader = Committee(Path(os.environ["MERIDIAN_TEST_ENGINES"]), path)
            image = Image.new("RGB", (150, 42), "white")
            ImageDraw.Draw(image).text((10, 5), "Ready 18", font_size=27, fill="black")
            observation = reader.observe("tiny", image)
            self.assertTrue(observation["text"])
            self.assertEqual(reader.read(image), reader.combine([observation]))
            with self.assertRaises(ValueError):
                reader.combine([dict(observation, reader="small")])

    def test_strip_assignment(self):
        try:
            if __package__:
                from .spot import split_words
            else:
                from spot import split_words
        except ModuleNotFoundError:
            self.skipTest("optional detection packages unavailable")
        quad = np.float32([[0, 0], [100, 0], [100, 20], [0, 20]])
        obs = dict(
            steps=[["a", 1.0, 0, 4], [" ", 1.0, 4, 6], ["b", 1.0, 6, 9]],
            content_width=100,
            stride=10.0,
        )
        rows = list(split_words(obs, quad, 100, 20))
        self.assertEqual([r["text"] for r in rows], ["a", "b"])
        self.assertEqual(rows[0]["box"], [0.0, 0.0, 50.0, 20.0])
        self.assertEqual(rows[1]["box"], [50.0, 0.0, 100.0, 20.0])


if __name__ == "__main__":
    unittest.main()
