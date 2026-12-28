"""Deliberately corrupt a known successful ledger projection. Test scorer sensitivity."""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import subprocess

from score_records import score


def check(doc, report, layout):
    def measure(projection):
        return score(doc, projection, layout)

    def edited():
        changed = deepcopy(report)
        table = changed["tables"][0]
        row = next(r for r in table["records"] if r["role"] == "data")
        return changed, table, row

    clean = measure(report)
    assert clean["complete"] == 37 and clean["complete_files"] == 1
    changed, table, row = edited()
    row["figures"][0]["decimal"] = "-0.01"
    result = measure(changed)
    assert result["wrong_decimal"] == 1 and result["complete"] == 36

    changed, table, row = edited()
    first, second = row["figures"][:2]
    assert first["decimal"] == second["decimal"]
    a, b = [next(c for c in row["cells"] if c["col"] == f["col"]) for f in (first, second)]
    a["words"], b["words"] = b["words"], a["words"]
    result = measure(changed)
    assert result["amount"] == 37 and result["period"] == result["complete"] == 35

    changed, table, row = edited()
    row["label_col"] = None
    result = measure(changed)
    assert result["amount"] == 37 and result["account"] == result["complete"] == 33

    changed, table, row = edited()
    row["figures"][0]["header"] = row["figures"][1]["header"]
    result = measure(changed)
    assert result["full_path"] == 37 and result["header_addresses"] == result["complete"] == 36

    changed, table, row = edited()
    table["columns"][1]["path"][0] = "Other XYZ"
    result = measure(changed)
    assert result["period"] == 37 and result["currency"] == result["sector"] == 28
    assert result["complete"] == 28 and result["incomplete_files_without_review"] == 1

    changed, table, row = edited()
    row["figures"].append(dict(row["figures"][0]))
    result = measure(changed)
    assert result["duplicate"] == 1 and result["complete"] == 36

    changed, table, row = edited()
    row["figures"].pop()
    result = measure(changed)
    assert result["missing"] == 1 and result["complete"] == 36
    print("Clean case and seven mutations passed.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("program", type=Path)
    parser.add_argument("layouts", type=Path)
    args = parser.parse_args()
    docs = json.loads((args.corpus / "truth.json").read_bytes())
    name = next(k for k, d in docs.items() if d["family"] == "wrapped" and d["variant"] == "original")
    file = args.layouts / (name + ".layout.json")
    projection = json.loads(subprocess.check_output([str(args.program.resolve()), "records", str(file)]))
    check(docs[name], projection, json.loads(file.read_bytes()))
