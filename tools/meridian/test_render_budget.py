"""Check PDFium bitmap allocation and plot retries against real PDF pages."""

import math
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import pypdfium2 as pdf

if __package__:
    from . import capture, meridian
else:
    import capture

    import meridian


class RenderBudgetTests(unittest.TestCase):
    def source(self, *sizes):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "sizes.pdf"
        doc = pdf.PdfDocument.new()
        try:
            for width, height in sizes:
                doc.new_page(width, height).close()
            doc.save(path)
        finally:
            doc.close()
        source = capture.Source(path)
        self.addCleanup(source.close)
        return source

    def test_actual_bitmap_sizes(self):
        # The fractional page used to allocate 12,005,760 pixels. The strip
        # rounded up to 12,001 because 4801 * (12000 / 4801) exceeds 12000.
        sizes = [(612, 792), (1428.25, 1761.75), (4801, 0.25), (0.5, 996000)]
        source = self.source(*sizes)
        expected = [(1530, 1980), (3119, 3847), (12000, 1), (1, 12000)]
        for n, dimensions in enumerate(expected, 1):
            with self.subTest(number=n):
                scale = source.page_scale(n, 180)
                self.assertEqual(tuple(math.ceil(x * scale) for x in sizes[n - 1]), dimensions)
                image, *_ = source.page(n, 180, False)
                self.assertEqual(image.size, dimensions)
                image.close()

    def test_custom_budget_retains_the_largest_fitting_scale(self):
        # 2400 x 2000 points at 180 DPI would allocate 30 million pixels.
        scale = capture.render_scale(2400, 2000, 180, max_pixels=5_000_000)
        self.assertEqual(capture.render_scale(612, 792, 180, max_pixels=5_000_000), 2.5)
        larger = math.nextafter(scale, math.inf)
        self.assertLessEqual(math.ceil(2400 * scale) * math.ceil(2000 * scale), 5_000_000)
        self.assertGreater(math.ceil(2400 * larger) * math.ceil(2000 * larger), 5_000_000)

    def test_invalid_inputs_fail_before_rendering(self):
        for invalid in (0, -1, math.nan, math.inf):
            for kwargs in ({"width": invalid}, {"height": invalid}, {"dpi": invalid}):
                with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                    capture.render_scale(**({"width": 612, "height": 792, "dpi": 180} | kwargs))
        for kwargs in ({"max_pixels": 0}, {"max_edge": 1.5}):
            with self.assertRaises(ValueError):
                capture.render_scale(612, 792, 180, **kwargs)

    def test_plot_retry_requires_a_distinct_scale(self):
        source = self.source((8000, 12), (64, 48))
        options = SimpleNamespace(
            dpi=216,
            trusted_native=False,
            stock={},
            spotter=None,
            lang="eng",
            crops=0,
            no_images=True,
        )
        flagged = dict(
            blocks=[], charts=[], anomalies=[dict(kind="incomplete_plot", tick_word_ids=[])]
        )
        # Force the layout signal while keeping both PDFium rendering paths live.
        with (
            patch.object(meridian, "analyze", return_value=flagged),
            patch.object(source, "page", wraps=source.page) as render,
        ):
            capped = meridian.read_page(source, 1, options, None, None)
            self.assertEqual(render.call_count, 1)
            self.assertNotIn("plot_retry", capped)
            self.assertFalse(capped["warnings"])
            ordinary = meridian.read_page(source, 2, options, None, None)
            self.assertEqual(render.call_count, 3)
            self.assertEqual(ordinary["plot_retry"]["width"], 128)


if __name__ == "__main__":
    unittest.main()
