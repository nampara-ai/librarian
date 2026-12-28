import unittest

from PIL import Image, ImageDraw
from ruled_groups import verify


def read(text, covered=True):
    return {"text": text, "covered": covered, "confidence": 0.9}


class GroupEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.page = {"width": 60, "height": 100, "words": []}
        self.image = Image.new("L", (60, 100), 255)
        self.cells = []
        draw = ImageDraw.Draw(self.image)
        for row in range(5):
            y = 20 * row
            draw.rectangle((10, y + 1, 15, y + 12), 0)
            draw.rectangle((17, y + 10, 19, y + 14), 0)
            draw.rectangle((24, y + 1, 43, y + 12), 0)
            if row:
                self.page["words"].append(
                    {
                        "text": "1,003",
                        "confidence": 0.9,
                        "bbox": {"x": 10, "y": y + 1, "w": 34, "h": 14},
                    }
                )
            self.cells.append(
                {
                    "group": 0,
                    "row": row,
                    "col": 0,
                    "rect": [0, y, 60, y + 18],
                    "ink": [10, y + 1, 44, y + 15],
                    "attempted": row == 0,
                    "words": [row - 1] if row else [],
                    "proposal": None,
                    "readings": [] if row else [read("1,003"), read("1,003", False)],
                }
            )
        self.check = {
            "cell": 0,
            "peers": [1, 2, 3],
            "text": "1,003",
            "commas": [[17, 10, 20, 15]],
            "parts": [
                {"rect": [10, 1, 16, 13], "readings": [read("1"), read("1")]},
                {"rect": [24, 1, 44, 13], "readings": [read("003"), read("003")]},
            ],
        }

    def audit(self):
        return verify([self.check], self.cells, [], self.page, self.image)

    def test_lost_leading_zeros_require_abstention(self):
        self.assertEqual(self.audit(), {0: "1,003"})
        self.check["parts"][1]["readings"][0]["text"] = "3"
        self.assertRaises(ValueError, self.audit)
        del self.check["text"]
        self.assertEqual(self.audit(), {0: None})

    def test_both_coverage_failures_and_uncovered_part(self):
        self.check["parts"][0]["readings"][1]["covered"] = False
        self.assertRaises(ValueError, self.audit)
        del self.check["text"]
        self.cells[0]["readings"][0]["covered"] = False
        self.assertRaises(ValueError, self.audit)

    def test_disallow_reuse_replacement_and_low_confidence(self):
        self.check["peers"] = [1, 1, 3]
        self.assertRaises(ValueError, self.audit)
        self.check["peers"] = [1, 2, 3]
        self.cells[0]["words"] = [3]
        self.assertRaises(ValueError, self.audit)
        self.cells[0]["words"] = []
        self.page["words"][2]["confidence"] = 0.79
        self.assertRaises(ValueError, self.audit)

    def test_contradiction_after_three_witnesses(self):
        self.page["words"][3]["text"] = "Units."
        self.assertEqual(self.audit(), {0: "1,003"})
        self.page["words"][3]["text"] = "31)"
        self.assertRaises(ValueError, self.audit)
        self.page["words"][3].update(text="31", confidence=0.79)
        self.page["words"].append(dict(self.page["words"][3], text="−", confidence=0.93))
        self.cells[4]["words"].insert(0, 4)
        self.assertRaises(ValueError, self.audit)

    def test_straddling_numeric_word_and_warning(self):
        self.page["words"][3]["bbox"].update(x=40, y=0)
        self.assertRaises(ValueError, self.audit)
        self.page["words"][3]["bbox"]["y"] = 81
        self.cells[0]["warning"] = "raised_digit"
        self.assertRaises(ValueError, self.audit)

    def test_check_actual_pixels_of_witness_and_candidate(self):
        self.check["parts"][0]["rect"][2] = 15
        self.assertRaises(ValueError, self.audit)
        self.check["parts"][0]["rect"][2] = 16
        # A square period sitting one pixel below its neighbors.
        patch = ImageDraw.Draw(self.image)
        for y in [40, 0]:
            patch.rectangle((17, y + 10, 19, y + 14), 255)
            patch.rectangle((17, y + 11, 19, y + 13), 0)
            self.cells[y // 20]["ink"][3] = y + 14
            if y == 0:
                self.check["commas"] = [[17, 11, 20, 14]]
            self.assertRaises(ValueError, self.audit)
            patch.rectangle((17, y + 10, 19, y + 14), 0)
            self.cells[y // 20]["ink"][3] = y + 15


if __name__ == "__main__":
    unittest.main()
