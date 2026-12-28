"""Reference accounting and mutation checks. Runs without Librarian."""

import argparse
import json
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from assess import aggregate, compare, reviewed
from create import CONTROLS, FACTORS, FAMILIES, sha


def check_reference(design):
    for k, t in enumerate(design["tables"]):
        slots = {}
        for c in design["cells"]:
            if c["t"] != k:
                continue
            for r in range(c["r"], c["r"] + c["rs"]):
                for j in range(c["c"], c["c"] + c["cs"]):
                    assert (r, j) not in slots
                    slots[r, j] = c
        assert len(slots) == t["rows"] * t["cols"]
        for col in range(1, t["cols"]):
            running = Decimal(0)
            for row in range(t["depth"], t["rows"]):
                c = slots[row, col]
                if "decimal" not in c:
                    assert c["text"] in ("", "-")
                    continue
                val = Decimal(c["text"].replace("(", "-").replace(")", "").replace(",", ""))
                assert str(val) == c["decimal"]
                if c["subtotal"]:
                    assert val == running
                else:
                    running += val
                assert slots[row, 0] == design["cells"][c["label"]]
                expected = [slots[j, col] for j in range(t["depth"]) if slots[j, col]["text"]]
                assert expected == [design["cells"][i] for i in c["heads"]]


def oracle(design):
    """Render reference as mock records, using word centers inside the source cell."""
    words = []
    tables = []
    for k, t in enumerate(design["tables"]):
        records = [
            {
                "row": r,
                "role": "header" if r < t["depth"] else "data",
                "figures": [],
                "label_col": 0,
                "cells": [],
            }
            for r in range(t["rows"])
        ]
        columns = [{"col": j, "header_cells": [], "path": []} for j in range(t["cols"])]
        for c in design["cells"]:
            if c["t"] != k:
                continue
            x, y, r, b = c["box"]
            refs = []
            for token in c["text"].split():
                refs.append(len(words))
                words.append({"text": token, "bbox": {"x": x, "y": y, "w": r - x, "h": b - y}})
            row = records[c["r"]]
            row["cells"].append(
                {
                    "row": c["r"],
                    "col": c["c"],
                    "text": c["text"],
                    "words": refs,
                    "rowspan": c["rs"],
                    "colspan": c["cs"],
                }
            )
            if c["r"] < t["depth"] and c["text"]:
                for j in range(c["c"], c["c"] + c["cs"]):
                    columns[j]["header_cells"].append([c["r"], c["c"]])
                    columns[j]["path"].append(c["text"])
            if "decimal" in c:
                if c["subtotal"]:
                    row["role"] = "total"
                row["figures"].append(
                    {
                        "parts": [c["c"]],
                        "col": c["c"],
                        "decimal": c["decimal"],
                        "header": columns[c["c"]]["header_cells"][-1],
                    }
                )
        tables.append({"page": 1, "review": [], "records": records, "columns": columns})
    return words, tables


def mutations(d):
    words, tables = oracle(d)
    n = d["tables"][0]["cols"] - 1
    rows = d["tables"][0]["rows"] - 2

    def probe(t):
        return reviewed(d, words, [t])[0]

    t = deepcopy(tables[0])
    t["columns"][1]["header_cells"][-1] = [1, 3]
    for r in t["records"][2:]:
        r["figures"][0]["header"] = [1, 3]
    assert probe(t)["wrong_owner"] == rows == probe(t)["unflagged_wrong_owner"]
    t["review"] = ["flag"]
    assert probe(t)["unflagged_wrong_owner"] == 0
    t = deepcopy(tables[0])
    f = t["records"][2]["figures"][0]
    f["decimal"] = str(-Decimal(f["decimal"]))
    assert probe(t)["wrong_value"] == 1
    t = deepcopy(tables[0])
    t["records"][2]["label_col"] = None
    assert probe(t)["incomplete"] == n
    t = deepcopy(tables[0])
    figs = t["records"][2]["figures"]
    figs.pop()
    figs.append(figs[0])
    assert probe(t)["omitted"] == 1 and probe(t)["wrong_owner"] == 1
    assert reviewed(d, words, [])[0]["omitted"] == rows * n


def check_files(folder, expected):
    raw = (folder / "truth.json").read_bytes()
    if sha(raw) != expected:
        raise ValueError("Reference hash mismatch")
    truth = json.loads(raw)
    manifest = truth["pages"]
    if {f.name for f in (folder / "pdfs").iterdir()} != {key + ".pdf" for key in manifest}:
        raise ValueError("Source directory contents changed")
    for k, spec in manifest.items():
        if sha((folder / "pdfs" / (k + ".pdf")).read_bytes()) != spec["pdf"]:
            raise ValueError("PDF hash mismatch")
    return truth


def verify(truth):
    if not __debug__:
        raise ValueError("Python checks are disabled")
    patterns = {f: set() for f in FAMILIES}
    pages = {}
    for key, p in truth["pages"].items():
        d = truth["designs"][key]
        check_reference(d)
        family = p["family"]
        if family in FAMILIES:
            assert len(d["tables"]) == 1
            vals = tuple(p["factors"][f] for f in FACTORS)
            assert set(vals) <= {0, 1}
            patterns[family].add(vals)
            mutations(d)
        else:
            assert family in CONTROLS and not d["tables"]
        counts, outcomes = reviewed(d, *oracle(d))
        assert counts["exact"] == counts["targets"] == counts["exact_at_address"]
        assert counts["printed_cells"] == counts["exact_cells"]
        pages[key] = (family, p["factors"], counts, outcomes)
    assert all(len(v) == 16 for v in patterns.values())
    summary = aggregate(pages)
    assert summary["all"]["targets"] == 2944 and summary["all"]["expected_tables"] == 48
    assert summary["all"]["control_pages"] == 6
    assert all(r["targets"] == 1472 for r in summary["by_factor"].values())
    assert compare(pages, pages)["regression_guard"] and not compare(pages, pages)["clean_gain"]
    return summary["all"]


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("corpus", type=Path)
    args = p.parse_args()
    study = json.loads(Path(__file__).with_name("study.lock").read_text())
    print(verify(check_files(args.corpus, study["truth"])))
