"""Reference accounting and mutation checks. Runs without Librarian."""

import argparse
import json
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from assess import aggregate, evaluate
from create import sha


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
        tables.append({"page": 1, "records": records, "columns": columns})
    return words, tables


def mutations(designs):
    d = designs["dense"]
    words, tables = oracle(d)
    base = tables[0]

    def probe(t):
        return evaluate(d, words, [t])[0]

    t = deepcopy(base)
    a, b = [t["records"][i + 2]["cells"][0] for i in (7, 13)]
    assert a["text"] == b["text"]
    a["words"], b["words"] = b["words"], a["words"]
    assert probe(t)["wrong_owner"] == 16
    t = deepcopy(base)
    a, b = t["columns"][1], t["columns"][3]
    assert a["path"][-1] == b["path"][-1]
    a["header_cells"][-1] = b["header_cells"][-1]
    for row in t["records"][2:]:
        row["figures"][0]["header"] = a["header_cells"][-1]
    assert probe(t)["wrong_owner"] == 16
    t = deepcopy(base)
    t["columns"][1]["path"].pop(0)
    t["columns"][1]["header_cells"].pop(0)
    assert probe(t)["incomplete"] == 16
    t = deepcopy(base)
    t["records"][2]["figures"][0]["decimal"] = "42.50"
    assert probe(t)["wrong_value"] == 1
    t = deepcopy(base)
    figs = t["records"][2]["figures"]
    assert figs[0]["decimal"] == figs[3]["decimal"]
    figs.pop(0)
    figs.append(figs[2])
    assert probe(t)["omitted"] == 1 and probe(t)["wrong_owner"] == 1
    t = deepcopy(base)
    t["records"][2]["figures"][0]["parts"] = [1, 2]
    assert probe(t)["wrong_owner"] == 2
    assert evaluate(d, words, [])[0]["omitted"] == 128
    d = designs["stacked"]
    words, tables = oracle(d)
    a, b = tables
    a["records"][2]["cells"][1]["words"] = b["records"][2]["cells"][1]["words"]
    counts = evaluate(d, words, tables)[0]
    assert counts["split_tables"] == 1 and counts["merged_tables"] == 1
    assert evaluate(designs["flow"], words, tables)[0]["control_pages_with_tables"] == 1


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
    designs = truth["designs"]
    cases = {}
    for case, d in designs.items():
        check_reference(d)
        counts, outcomes = evaluate(d, *oracle(d))
        assert counts["exact"] == counts["targets"] == counts["exact_at_address"]
        assert counts["printed_cells"] == counts["exact_cells"]
        assert counts["totals_targets"] == counts["totals_exact_with_role"]
        cases[case] = (counts, outcomes)
    pages = {k: (p["case"], p["paint"], *cases[p["case"]]) for k, p in truth["pages"].items()}
    summary = aggregate(pages)
    assert summary["all"]["targets"] == 7208 and summary["all"]["expected_tables"] == 152
    assert summary["across_paints"]["stable_exact"] == 901
    mutations(designs)
    return summary["all"]


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("corpus", type=Path)
    args = p.parse_args()
    study = json.loads(Path(__file__).with_name("study.lock").read_text())
    print(verify(check_files(args.corpus, study["truth"])))
