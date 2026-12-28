import unittest

from PIL import Image, ImageDraw
from ruled_touching import verify


class TouchingTests(unittest.TestCase):
    def setUp(self):
        self.image = Image.new("L", (30, 60), 255)
        ImageDraw.Draw(self.image).rectangle((1, 1, 14, 10), 0)
        self.cells = [
            {
                "group": 0,
                "row": i,
                "rect": [0, 12 * i, 20, 12 * i + 12],
                "words": [i - 1] if i else [],
            }
            for i in range(4)
        ]
        self.words = [{"text": ch, "confidence": 0.9} for ch in "223"]
        self.cells[0].update(
            ink=[1, 1, 15, 11],
            attempted=True,
            proposal="37",
            readings=[{"text": "37", "covered": True, "confidence": 0.91} for _ in range(2)],
        )
        self.vote = {"rect": [1, 1, 8, 11], "examples": [[1, 0], [2, 0]]}
        self.check = {
            "cell": 0,
            "prior_count_matches": False,
            "spans": [{"rect": [1, 1, 15, 11], "slots": 2, "pitch": 7}],
            "glyphs": [self.vote, None],
            "conflicts": [{"position": 0, "proposed_example": [3, 0]}],
        }

    def audit(self):
        return verify([self.check], self.cells, self.words, self.image)

    def test_conflict_and_abstention_are_distinct(self):
        counts, seen = self.audit()
        self.assertEqual(seen, {0: {0: ("2", True)}})
        self.assertEqual(counts["flags"], 1)
        self.check["conflicts"] = []
        self.assertRaises(ValueError, self.audit)
        self.check["glyphs"] = [None, None]
        self.assertEqual(self.audit()[1], {0: {}})
        self.check["text"] = "27"
        self.assertRaises(ValueError, self.audit)

    def test_require_original_comparison_both_votes_and_independent_rows(self):
        self.check["conflicts"][0]["proposed_example"] = [1, 0]
        self.assertRaises(ValueError, self.audit)
        self.check["conflicts"][0]["proposed_example"] = [3, 0]
        self.words[1]["text"] = "7"
        self.assertRaises(ValueError, self.audit)
        self.words[1]["text"] = "2"
        self.cells[1]["rect"] = self.cells[0]["rect"]
        self.assertRaises(ValueError, self.audit)

    def test_altered_box_or_disconnected_ink(self):
        self.vote["rect"][2] = 9
        self.assertRaises(ValueError, self.audit)
        self.vote["rect"][2] = 8
        self.check["spans"][0]["pitch"] = 9
        self.assertRaises(ValueError, self.audit)
        self.check["spans"][0]["pitch"] = 7
        ImageDraw.Draw(self.image).line((7, 1, 7, 10), 255)
        self.assertRaises(ValueError, self.audit)


if __name__ == "__main__":
    unittest.main()
