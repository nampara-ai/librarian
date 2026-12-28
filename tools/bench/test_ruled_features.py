import unittest
from collections import Counter

import numpy as np
from PIL import Image, ImageDraw
from ruled_features import (
    PANELS,
    alternate_boxes,
    consensus,
    disagreements,
    evidence,
    features,
    measure,
    project,
    raster,
    vote,
)


def cell(i):
    return dict(group=0, row=i, rect=[0, 10 * i, 8, 10 * i + 10])


class FeatureTests(unittest.TestCase):
    def test_projection_matches_individual_inverse_transforms(self):
        tiles = np.random.default_rng(36).random((5, 28, 28))
        tiles[0, :, 0] = 1
        tiles[2, :, -1] = 0
        expected = np.array(
            [np.fft.irfftn(x * np.gradient(np.gradient(x))).T[:, :3].flat[:57] for x in tiles]
        )
        np.testing.assert_allclose(project(tiles), expected, atol=1e-14)
        np.testing.assert_allclose(project(tiles[2:3]), expected[2:3], atol=1e-14)

    def test_blank_clipped_and_low_contrast_windows(self):
        for color in (0, 255):
            self.assertIsNone(raster(Image.new("L", (8, 10), color), [0, 0, 8, 10]))
        image = Image.new("L", (8, 10), 255)
        draw = ImageDraw.Draw(image)
        draw.rectangle((0, 0, 4, 9), 245)
        self.assertIsNone(raster(image, [0, 0, 8, 10]))
        draw.rectangle((0, 0, 4, 9), 10)
        self.assertIsNone(raster(image, [-1, 0, 8, 10]))
        self.assertIsNone(raster(image, [0, 0, 8, 5]))
        x = raster(image, [0, 0, 8, 10])
        values = features(np.stack([x, x * 0]))
        for name, size in (("pixels", 784), ("pool", 49), ("fourier", 57), ("packed", 57)):
            self.assertEqual(values[name].shape, (2, size))
            np.testing.assert_allclose(np.linalg.norm(values[name], axis=1), [1, 0])
        self.assertLess(values["packed"].min(), 0)

    def test_eight_classes_outside_target_and_two_witnesses(self):
        samples = [(10, 8, cell(i), str(i), None) for i in range(8)]
        self.assertEqual(evidence(samples, (10, 8, cell(2))), [])
        self.assertEqual(evidence(samples, (10, 8, cell(9))), list(range(8)))
        self.assertEqual(evidence(samples, (10, 2, cell(9))), [])
        support = [samples[0], samples[0], samples[1]]
        scores = np.array([0.95, 0.85, 0.6])
        self.assertEqual(vote(scores, [0, 1, 2], support), ("0", None))
        support[0] = (10, 8, cell(0), "0", [0, 3])
        support[1] = (10, 8, cell(2), "0", [2, 1])
        refs = []
        self.assertEqual(vote(scores, [0, 1, 2], support, refs), ("0", "0"))
        self.assertEqual(refs, [[0, 3], [2, 1]])
        scores[2] = scores[1]
        self.assertEqual(vote(scores, [0, 1, 2], support), ("0", None))
        self.assertEqual(vote(scores, [], support), (None, None))

    def test_only_internal_edges_move_and_vertical_bounds_follow_ink(self):
        image = Image.new("L", (20, 12), 255)
        draw = ImageDraw.Draw(image)
        draw.rectangle((1, 3, 18, 10), 0)
        draw.point((7, 1), 0)
        span = [1, 1, 19, 11]
        self.assertEqual(list(alternate_boxes(image, span, span)), [])
        edge = list(alternate_boxes(image, [1, 3, 7, 11], span))
        self.assertEqual(edge, [[1, 3, 6, 11], [1, 1, 8, 11]])
        middle = list(alternate_boxes(image, [7, 1, 13, 11], span))
        self.assertEqual(len(middle), 8)
        self.assertIn([8, 3, 12, 11], middle)

    def test_any_dissent_vetoes_agreement(self):
        self.assertIsNone(consensus({"native": "4"}))
        pos = dict(pool_two="4", fourier_two="4")
        self.assertEqual(consensus(pos), "4")
        self.assertIsNone(consensus(dict(pos, native="9")))
        self.assertEqual(consensus(dict(pos, native="9"), PANELS["pool_fourier"]), "4")
        self.assertIsNone(consensus(dict(pos, pool_two="5"), PANELS["pool_fourier"]))
        self.assertIsNone(consensus(dict(native="4", fourier="4")))

    def test_flags_keep_zeroes_punctuation_and_unaligned_separate(self):
        cells = [dict(cell(0), proposal="0,1"), dict(cell(1), proposal="1")]
        key = [[*cells[0]["rect"], "0,2"], [*cells[1]["rect"], "11"]]
        guesses = {
            0: [dict(fourier="0"), dict(fourier="8"), dict(fourier="2")],
            1: [dict(fourier="2")],
        }
        counts = Counter()
        measure(counts, guesses, cells, key)
        self.assertEqual(counts["fourier_caught"], 2)
        self.assertEqual(disagreements("0,1", guesses[0], "fourier"), [2])
        self.assertEqual(disagreements("01", guesses[0], "fourier"), [])
        self.assertEqual(counts["fourier_right"], 2)
        self.assertEqual(counts["nondigit_votes"], 1)
        self.assertEqual(counts["unaligned_votes"], 1)
        self.assertEqual(cells[0]["proposal"], "0,1")
