import unittest
from bounds import automatic, filter_region


class Image:
    height = width = stride = 32

    def __init__(self):
        self.samples_mv = bytearray([255]*1024)


class Ownership(unittest.TestCase):
    region = [0, 0, 16, 16]
    box = dict(x=6, y=3, w=8, h=9)

    def test_overhang_and_unexplained_ink(self):
        image = Image()
        self.assertEqual(filter_region(self.region, self.box, image), 'kept')
        image.samples_mv[12*32+2:12*32+8] = bytes(6)
        self.assertEqual(filter_region(self.region, self.box, image), 'other_ink')
        self.assertEqual(filter_region([0, 0, 10, 16], self.box, image), 'overhang')

    def test_require_a_unique_cell_and_source(self):
        image = Image()
        hit = dict(original='XYZ', bbox=self.box, changes=[dict(bbox=self.box)])
        cells = [(self.region, 'XYZ')]
        self.assertEqual(automatic(hit, [], image, True), 'no_box')
        self.assertEqual(automatic(hit, cells*2, image, True), 'ambiguous')
        self.assertEqual(automatic(hit, [(self.region, 'X')], image, True), 'different_text')
        self.assertEqual(automatic(hit, cells, image, True), 'kept')
        hit['changes'][0]['bbox'] = self.box | dict(x=20)
        self.assertEqual(automatic(hit, cells, image, True), 'outside_change')


if __name__ == '__main__':
    unittest.main()
