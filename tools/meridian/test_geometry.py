"""Small structural tests using generated shapes, without benchmark material."""

from unittest import TestCase, main

from PIL import Image, ImageDraw

if __package__:
    from .geometry import analyze, render_markdown
else:
    from geometry import analyze, render_markdown


def word(words, text, x, y, width=20, height=10):
    words.append(
        dict(
            id=len(words),
            text=text,
            box=[x - width / 2, y - height / 2, x + width / 2, y + height / 2],
        )
    )


class GeometryTests(TestCase):
    def test_signed_cells_spans_and_visible_unassigned_ink(self):
        words = []
        word(words, "Group", 220, 20)
        for i, label in enumerate(("A", "B", "C")):
            word(words, label, 150 + 70 * i, 40)
        for i, values in enumerate(
            (("23", "(6.00)", "7"), ("12", None, None), ("32", "60", "91"), ("13", "80", "90"))
        ):
            word(words, f"Line{i}", 40, 60 + 20 * i)
            for j, value in enumerate(values):
                if value:
                    word(words, value, 165 + 70 * j, 60 + 20 * i)
        lines = [[x, 30 if x in (185, 255) else 10, x, 130] for x in (10, 115, 185, 255, 325)]
        image = Image.new("L", (340, 150), 255)
        draw = ImageDraw.Draw(image)
        draw.rectangle((225, 75, 235, 84), outline=0, width=2)
        result = analyze(words[::-1], 340, 150, lines, image)
        (table,) = result["tables"]
        self.assertEqual(table["column_paths"], [["Group", x] for x in "ABC"])
        self.assertEqual(table["rows"][0]["cells"][1]["value"], "-6.00")
        self.assertIn("| Line1 | 12 |  |  |", render_markdown(result))
        (warning,) = result["anomalies"]
        self.assertEqual(
            (warning["kind"], warning["row"], warning["column"]), ("unassigned_cell_ink", 1, 1)
        )
        self.assertCountEqual(
            [i for block in result["blocks"] for i in block["word_ids"]], range(len(words))
        )

    def test_axis_bounds_and_nonlinear_negative_control(self):
        lines = [[30, 150, 230, 150]]
        words = []
        for i in range(4):
            word(words, str(30 - 10 * i), 14, 30 + 40 * i)
        for i, y in enumerate([50, 110, 85]):
            x = 50 + 60 * i
            word(words, "Q" + str(i), x + 15, 160)
            lines.extend([[x, y, x + 30, y], [x, y, x, 150], [x + 30, y, x + 30, 150]])
        (chart,) = analyze(words, 250, 200, lines)["charts"]
        for point, truth in zip(chart["points"], (25, 10, 16.25), strict=True):
            lo, hi = point["value_interval"]
            self.assertTrue(lo <= truth <= hi and hi - lo < 4)
            self.assertIsNone(point["value"])
        words[1]["text"] = "12"
        self.assertFalse(analyze(words, 250, 200, lines)["charts"])

    def test_printed_series_and_ambiguous_second_label(self):
        words = []
        for i, value in enumerate([11, 14, 10, 16]):
            x = 40 + 80 * i
            word(words, str(i), x, 200)
            word(words, str(value), x, 260 - 10 * value)
            if i:
                word(words, "+3%", x - 40, 180)
        (chart,) = analyze(words, 320, 240, [])["charts"]
        self.assertEqual([p["y"] for p in chart["points"]], ["11", "14", "10", "16"])
        self.assertEqual(len(chart["intervals"]), 3)
        word(words, "19", 120, 70)
        uncertain = analyze(words, 320, 240, [])
        self.assertFalse(uncertain["charts"])
        self.assertEqual(uncertain["anomalies"][0]["kind"], "incomplete_plot")

    def test_column_order_and_gap_preserve_source(self):
        words = []
        for i in (1, 2, 4):
            word(words, f"{i}. Heading", 65, 90 * i, 105, 17)
            for j in range(3):
                word(words, "left", 65, 90 * i + 20 + j * 14, 88)
                word(words, "right", 270, 90 * i + 20 + j * 14, 88)
        result = analyze(words[::-1], 360, 450, [])
        text = render_markdown(result)
        self.assertLess(text.rindex("left"), text.index("right"))
        (issue,) = result["anomalies"]
        self.assertEqual(issue["kind"], "section_gap")
        self.assertNotIn("3. Heading", text)


if __name__ == "__main__":
    main()
