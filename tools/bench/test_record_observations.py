"""Development checks on invented labels, separate from the transfer inputs."""

import unittest

from record_observations import scalar, series


def sample(values, header="Temperature", ordinals=None):
    def column(i, title):
        return {"col": i, "path": [title], "header_cells": [[0, i]], "inferred_cells": []}

    def record(i, value):
        raw = [f"Probe {i}", value]
        if ordinals:
            raw.insert(0, ordinals[i - 1])
        return {
            "row": i,
            "role": "data",
            "label_col": int(bool(ordinals)),
            "cells": [{"text": t, "col": j} for j, t in enumerate(raw)],
        }

    labels = ["Line", "Unit", header] if ordinals else ["Unit", header]
    return {
        "page": 1,
        "element": "s",
        "columns": [column(i, h) for i, h in enumerate(labels)],
        "records": [record(i, v) for i, v in enumerate(values, 1)],
    }


class TestMeasurements(unittest.TestCase):
    def test_magnitude(self):
        for raw in ("01.5", "−(1.2)", "12%", "$7.12", "1,23", "5,550", "NaN", "10.2kg"):
            self.assertIsNone(scalar(raw))
        self.assertEqual(scalar("(1,200.0030)"), ("-1200.0030", 4))
        self.assertEqual(scalar("−0.0"), ("-0.0", 1))
        self.assertEqual(scalar("1234567890123456789.4567"), ("1234567890123456789.4567", 4))

    def test_evidence(self):
        values = ["−8.2", "10", "17.250"]
        rows = list(series(sample(values, ordinals=["7.", "8.", "9."])))
        self.assertEqual([r["raw"] for r in rows], values)
        self.assertEqual([r["scale"] for r in rows], [1, 0, 3])
        self.assertEqual(rows[1]["header_cells"], [[0, 2]])
        for table in (
            sample(values, ordinals=["7", "8", "10"]),
            sample(["123", "456"]),
            sample(values, "Postal code"),
            sample(["10.2", "1,34", "9.4"]),
        ):
            self.assertEqual(list(series(table)), [])
        for change in ("duplicate", "sign", "superscript"):
            table = sample(values[:2])
            cells = table["records"][0]["cells"]
            if change == "duplicate":
                cells[0]["text"] = "Probe 2"
            elif change == "sign":
                cells.append({"text": "−", "col": 2})
            else:
                cells[1]["spans"] = [{"superscript": True}]
            self.assertEqual(list(series(table)), [])


if __name__ == "__main__":
    unittest.main()
