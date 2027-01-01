"""Invariants for real-valued optical evidence, with no model downloads."""

import unittest

import numpy as np
from PIL import Image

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
