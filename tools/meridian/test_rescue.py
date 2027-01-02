"""Controls for additional optical passes on an unrecognized visible page."""

import unittest
from unittest.mock import Mock

from PIL import Image, ImageDraw

try:
    if __package__:
        from .rescue import rescue, restore
        from .tiles import adjudicate, duplicate, inspect, windows
    else:
        from rescue import rescue, restore
        from tiles import adjudicate, duplicate, inspect, windows
    available = True
except ModuleNotFoundError as error:
    if error.name not in ("cv2", "onnxruntime", "rapidfuzz"):
        raise
    available = False


@unittest.skipUnless(available, "optional detection dependencies unavailable")
class RecoveryTests(unittest.TestCase):
    def test_uniform(self):
        detector = Mock()
        for color in ["white", "black", "gray"]:
            words, evidence = rescue(Image.new("RGB", (32, 18), color), detector)
            self.assertEqual(words, [])
            self.assertTrue(evidence["uniform"])
        detector.page.assert_not_called()

    def test_sideways(self):
        image = Image.new("RGB", (120, 80), "white")
        ImageDraw.Draw(image).text((30, 8), "Visible", fill="black")
        word = dict(
            box=[10, 20, 40, 90],
            polygon=[[10, 20], [40, 20], [40, 90], [10, 90]],
            text="Visible",
            confidence=0.95,
        )
        box = restore(word, 120)
        self.assertEqual(box["box"], [30, 10, 100, 40])
        self.assertEqual(box["polygon"], [[100, 10], [100, 40], [30, 40], [30, 10]])
        detector = Mock()
        detector.page.side_effect = [([], {}), ([word], {})]
        words, log = rescue(image, detector)
        self.assertEqual([x["box"] for x in words], [[30, 10, 100, 40]])
        self.assertEqual([x["turn"] for x in log["passes"]], [0, 90])
        self.assertTrue(log["needs_review"])

    def test_weak(self):
        detector = Mock()
        detector.page.return_value = (
            [dict(box=[0, 0, 8, 9], polygon=[], text="1", confidence=0.62)],
            {},
        )
        image = Image.new("RGB", (16, 16), "white")
        image.putpixel((4, 4), (0, 0, 0))
        words, log = rescue(image, detector)
        self.assertEqual(words, [])
        self.assertEqual(len(log["passes"]), 2)

    def test_tile_boundaries(self):
        for w, h in [(19, 51), (63, 8), (16, 22)]:
            counts = Image.new("L", (w, h))
            for x, y, r, b in windows(w, h):
                counts.paste(1, (x, y, r, b))
            self.assertEqual(counts.getextrema(), (1, 1))
        self.assertTrue(duplicate([5, 10, 35, 37], [4, 10, 34, 35]))
        self.assertFalse(duplicate([5, 10, 35, 37], [35, 10, 78, 33]))
        detector = Mock()
        self.assertEqual(inspect(Image.new("L", (20, 40), 255), detector, None)[0], [])
        detector.regions.assert_not_called()

    def test_tile_votes(self):
        a = dict(text="TEN", confidence=0.77)
        b = dict(text="Ten", confidence=0.69)
        self.assertIs(adjudicate(a, b), a)
        self.assertIsNone(adjudicate(a, dict(b, text="Tin")))
        self.assertIsNone(adjudicate(a, dict(b, unresolved=True)))
        self.assertIsNone(adjudicate(dict(a, text=""), dict(b, text="")))
