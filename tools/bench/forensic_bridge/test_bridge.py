"""Independent component invariants. No benchmark imports or input files."""

import random
import unittest
from collections import Counter
from itertools import pairwise

import bridge

g = bridge.geometry
p = bridge.physical


def word(i, s, x, w=4):
    return p.W(i, s, x, x + w, 8, 10)


def table(values, headers=("A", "B")):
    return dict(
        columns=[[h] for h in headers],
        rows=[
            dict(
                label="Item",
                values=values,
                formats=["amount"] * 2,
                word_ids=[[0], [1] if values[1] else []],
            )
        ],
    )


class Check(unittest.TestCase):
    def test_unequal_inverse(self):
        rand = random.Random(20261227)  # noqa: S311 - reproducible geometry test
        for _ in range(1000):
            edges = [rand.uniform(-100, 100)]
            for _ in range(rand.randint(1, 13)):
                edges.append(edges[-1] + rand.uniform(50, 135))
            mids = [(a + b) / 2 for a, b in pairwise(edges)]
            got = g.solve(edges[0], edges[-1], mids)
            for a, b in zip(got, edges, strict=True):
                self.assertAlmostEqual(a, b)

    def test_impossible(self):
        for mids in ([], [45, 41], [2, 4], [12, 30, 37]):
            self.assertIsNone(g.solve(0, 100, mids))

    def test_shift_sign(self):
        for offset in (0, 13, 101):
            for x, values in [(42, ["-19", "8"]), (56, ["19", "-8"])]:
                body = [
                    word(1, "19", offset + 30),
                    word(2, "-", offset + x),
                    word(3, "8", offset + 63),
                ]
                slots = g.decode(body, [offset, offset + 50, offset + 100], [offset + 50], 10)
                self.assertEqual([v.amount for v in slots], values)
                self.assertEqual([w.i for v in slots for w in v.tokens], [1, 2, 3])

    def test_no_joins(self):
        for body, rails in [
            ([word(1, "9", 22), word(2, "5", 29)], []),
            ([word(1, "9", 22), word(2, "-", 29)], [28]),
            ([word(1, "9", 22), word(2, "-", 48)], []),
            ([word(1, "(", 22), word(2, "1", 29)], []),
        ]:
            self.assertIsNone(g.decode(body, [0, 50, 100], rails, 10))

    def test_marker_zero(self):
        slots = g.decode([word(0, "-", 20), word(1, "0", 68)], [0, 50, 100, 150], [], 10)
        self.assertEqual(slots[0].amount, None)
        self.assertEqual(slots[1].amount, "0")
        self.assertIsNone(slots[2])

    def test_monotone_extension(self):
        old = table(["8", None])
        bigger = table(["8", "9"])
        bigger["reconstruction"] = dict(method="printed")
        self.assertEqual(bridge.fuse({}, [old], [bigger], Counter()), [bigger])
        for extra in (table(["-8", "9"]), table(["8", "9"], ("C", "B"))):
            self.assertEqual(bridge.fuse({}, [old], [extra], Counter()), [old])

    def test_year_hierarchy(self):
        headers = [word(0, "2021", 40), word(1, "2020", 90)]
        native = dict(records=[dict(cells=[dict(words=[0, 1])])])
        rows = {i: (i, [], [word(i * 2, "5", 40), word(i * 2 + 1, "7", 90)]) for i in range(1, 4)}
        model = g.years(native, rows, [headers], 1, 10)
        self.assertEqual([[p.ids(group) for group in path] for path in model.paths], [[[0]], [[1]]])
        repeated = [headers[0], word(1, "2021", 90)]
        self.assertIsNone(g.years(native, rows, [repeated], 1, 10))
        stamp = [word(2, "Year", 1), word(3, "ended", 8)]
        ok = bridge.annual.header([stamp + headers], [0], {0, 1, 2, 3})
        self.assertEqual(ok[1], headers)
        self.assertIsNone(bridge.annual.header([stamp + repeated], [0], {0, 1, 2, 3}))
        self.assertIsNone(bridge.annual.header([stamp + headers], [0], {0, 1, 2}))

    def test_singleton_partition(self):
        xs = [20, 70, 120, 170]
        labels = [[word(0, "A", 18)], [word(1, "B", 118)]]
        self.assertEqual(bridge.hierarchy.partition(labels, xs), [(0, 1), (1, 4)])
        labels[0] = [word(0, "A", 32)]
        self.assertIsNone(bridge.hierarchy.partition(labels, xs))

    def test_retain_heading_word_identity(self):
        old = table(["8", "9"], ("A Q1", "B Q1"))
        old["header_word_ids"] = [[[2, 3]], [[4, 5]]]
        new = table(["8", "9"])
        new.update(
            reconstruction=dict(method="centered"),
            review=[],
            header_word_ids=[[[2], [3]], [[4], [5]]],
            columns=[["A", "Q1"], ["B", "Q1"]],
        )
        self.assertTrue(bridge.refinement(old, new))
        new["header_word_ids"][0][0] = [4]
        self.assertFalse(bridge.refinement(old, new))
        new["header_word_ids"][0][0] = [2]
        new["rows"][0]["values"][1] = "-9"
        self.assertFalse(bridge.refinement(old, new))

    def test_unsourced_sign(self):
        ls = [[word(0, "Stub", 3), word(1, "-", 25), word(2, "9", 31)]]
        native = {
            "records": [
                {
                    "row": 0,
                    "role": "data",
                    "label_col": 0,
                    "cells": [dict(col=0, words=[0]), dict(col=1, words=[2])],
                }
            ]
        }
        self.assertFalse(g.witnesses(native, ls, {0: 0, 1: 0, 2: 0}))
        native["records"][0]["cells"][1]["words"].insert(0, 1)
        self.assertTrue(g.witnesses(native, ls, {0: 0, 1: 0, 2: 0}))


if __name__ == "__main__":
    unittest.main()
