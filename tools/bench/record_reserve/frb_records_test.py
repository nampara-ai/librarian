"""Synthetic score checks, independent of any published or parsed rows."""

import unittest

from frb_records import compare, header, label, numeric, paired

GOLD = {"family": "h8", "headers": ["2020q1", "2020q2"], "body": [["items", ["1", "-2"]]]}


def result(first="1", second="-2", name="Items", paths=("2020 Q1", "2020 Q2")):
    return {
        "columns": [{"col": j, "path": [p]} for j, p in enumerate(paths, 1)],
        "records": [
            {
                "label_col": 0,
                "cells": [{"col": j, "text": v} for j, v in enumerate((name, first, second))],
                "figures": [{"col": 1, "decimal": first}, {"col": 2, "decimal": second}],
            }
        ],
    }


class Judge(unittest.TestCase):
    def test_changes(self):
        full, hit = compare(GOLD, [result()])
        assert full["exact"] == full["exact_n"] == 2
        assert full["label_vector"] == full["ordered_values"] == full["cell_tail"] == 1
        miss, other = compare(GOLD, [result(second="2")])
        assert miss["wrong"] == miss["opposite_sign"] == miss["exact"] == 1
        assert not miss["ordered_values"]
        delta = paired({1: GOLD}, {1: hit}, {1: other})["all"]
        assert delta["exact_lost"] == 1 and delta["exact_gained"] == 0

    def test_ambiguity(self):
        double, _ = compare(GOLD, [result(), result()])
        assert double["exact"] == 0 and double["multiple"] == 2
        dup, _ = compare({**GOLD, "body": GOLD["body"] * 2}, [result()])
        assert dup["exact_n"] == 0 and dup["ordered_values_n"] == 2 and dup["ordered_values"] == 1
        conflict, _ = compare(GOLD, [result(), result(second="99")])
        assert conflict["exact"] == 0 and conflict["multiple"] == 2

    def test_structure(self):
        for bad in [[], [result(paths=("Q1", "Q2"))], [result(name="total")]]:
            lost, _ = compare(GOLD, bad)
            assert lost["exact"] == 0 and lost["unassigned"] == 2
        swap, _ = compare(GOLD, [result(paths=("2020 Q2", "2020 Q1"))])
        assert swap["wrong"] == 2 and swap["exact"] == 0

    def test_norm(self):
        assert label("12 Items2,3") == "items"
        assert label("60-month") != "month"
        assert numeric("− 2,400.00") == "-2400"
        assert header("2020 Q1r") == "2020q1"
        assert header("2020 Sep") == "2020sep"
        assert header("2019 Q1") != header("2020 Q1")


if __name__ == "__main__":
    unittest.main()
