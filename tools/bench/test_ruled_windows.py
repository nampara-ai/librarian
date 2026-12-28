import hashlib
import json
import unittest
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory

from blake3 import blake3
from PIL import Image, ImageDraw
from ruled_windows import audit, compare, union, verify


class WindowTests(unittest.TestCase):
    def setUp(self):
        self.image = Image.new("L", (20, 132), 255)
        self.cells, self.words, sources = [], [], []
        for i in range(11):
            y = i * 12
            cell = dict(
                group=0,
                row=i,
                rect=[0, y, 20, y + 12],
                ink=[1, y + 1, 19, y + 11],
                words=[i - 1] if i else [],
                attempted=False,
                proposal=None,
                readings=[],
            )
            self.cells.append(cell)
            if i:
                boxes = [[1, y + 1, 8, y + 11], [9, y + 8, 10, y + 11], [11, y + 1, 18, y + 11]]
                self.words.append(dict(text=f"{i % 8}.1", confidence=0.9))
                sources.append(dict(cell=i, rects=boxes))
            else:
                boxes = [[1, 1, 15, 11], [16, 8, 17, 11]]
            for x, t, r, b in boxes:
                ImageDraw.Draw(self.image).rectangle((x, t, r - 1, b - 1), 0)
        self.vote = dict(rect=[1, 1, 8, 11], examples=[[1, 0], [9, 0]])
        self.mark = dict(rect=[16, 8, 17, 11], examples=[[1, 1], [2, 1]])
        self.pair = dict(
            cell=0,
            spans=[
                dict(rect=[1, 1, 15, 11], slots=2, pitch=7),
                dict(rect=[16, 8, 17, 11], slots=1),
            ],
            cuts=None,
            windows=[self.vote, None, self.mark],
        )
        self.study = dict(pairs=[self.pair], sources=sources, skipped=0)

    def verify(self):
        return verify(self.study, self.cells, self.words, self.image)

    def test_original_labels_and_row_independence(self):
        self.assertEqual(self.verify(), {0: (None, ("1", None, "."))})
        self.words[1]["text"] = "2,1"
        self.assertRaises(ValueError, self.verify)
        self.words[1]["text"] = "2.1"
        self.cells[9]["row"] = 1
        self.assertRaises(ValueError, self.verify)
        self.cells[9]["row"] = 0
        self.assertRaises(ValueError, self.verify)

    def test_missing_or_corrupt_metadata(self):
        self.pair["text"] = "14."
        self.assertRaises(ValueError, self.verify)
        del self.pair["text"]
        self.pair["spans"][0]["pitch"] = 8
        self.assertRaises(ValueError, self.verify)
        self.pair["spans"][0]["pitch"] = 7
        self.study["sources"].pop(8)
        self.assertRaises(ValueError, self.verify)
        self.vote["examples"][1] = [2, 2]
        self.assertTrue(self.verify())
        self.study["sources"][0]["rects"][1][0] = 5
        self.assertRaises(ValueError, self.verify)

    def test_changed_review_and_unmarked_control(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            control = root / "control"
            control.mkdir()
            self.image.save(root / "test.png")
            data = (root / "test.png").read_bytes()
            source = blake3(data).hexdigest()
            keys = [dict(file="test.png", sha256=hashlib.sha256(data).hexdigest(), cells=[])]
            page = dict(width=20, height=132, words=self.words)
            layout = dict(source_blake3=source, pages=[page], document=dict(elements=[]))
            (root / "test.layout.json").write_text(json.dumps(layout))
            review = dict(source_blake3=source, width=20, height=132, cells=self.cells)
            (control / "test.json").write_text(json.dumps(review))
            review["window_study"] = self.study
            (root / "test.json").write_text(json.dumps(review))
            self.assertEqual(audit(keys, root, root, control, root)["outside"], 1)
            self.cells[0]["attempted"] = True
            (root / "test.json").write_text(json.dumps(review))
            with self.assertRaisesRegex(ValueError, "default review changed"):
                audit(keys, root, root, control, root)

    def test_supplement_requires_compatible_shared_positions(self):
        cuts = ("1", None, None)
        self.assertEqual(union(cuts, ("2", ".", "3")), cuts)
        self.assertEqual(union(cuts, ("1", "3")), cuts)
        counts = Counter()
        compare(counts, "1.3", cuts, (None, ".", "3"), True)
        for name in ("added_mark_right", "added_digit_right", "extra_full", "union_exact"):
            self.assertEqual(counts[name], 1)
        self.assertEqual(counts["uncertain_additions"], 2)

    def test_unaligned_and_invalid_fills(self):
        counts = Counter()
        compare(counts, "123", None, ("1", "2"), False)
        self.assertEqual(counts["union_digit_right"], 0)
        self.assertEqual(counts["union_full_wrong"], 1)
        self.assertEqual(counts["unaligned_additions"], 2)
        compare(counts, "1,3", None, ("1", ".", "2"), False)
        self.assertEqual(counts["added_mark_wrong"], 1)
        self.assertEqual(counts["added_digit_wrong"], 1)
        for ref in ("", "-"):
            compare(counts, ref, None, ("1", None), False)
        self.assertEqual(counts["union_blank_fills"], 1)
        self.assertEqual(counts["union_dash_fills"], 1)


if __name__ == "__main__":
    unittest.main()
