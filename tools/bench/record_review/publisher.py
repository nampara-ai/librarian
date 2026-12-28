"""Exploratory review workload on an existing private FRB run. Never upload source records."""

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

from blake3 import blake3

BENCH = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(BENCH), str(BENCH / "record_reserve")]

from frb_records import TRUTH, compare, fingerprint, sha  # noqa: E402
from record_geometry import route  # noqa: E402


def count(work, arm, truth, totals):
    observed = Counter()
    output = {key: Counter(figures=0) for key in ("all", "table_hold", "page_hold", "geometry")}
    for key, ref in truth.items():
        pdf = (work / "pages" / f"{key}.pdf").read_bytes()
        raw = (arm / "layouts" / f"{key}.layout.json").read_bytes()
        doc = json.loads((arm / f"{key}.json").read_bytes())
        if (
            sha(pdf) != ref["file"]
            or doc["source_blake3"] != blake3(pdf).hexdigest()
            or doc["layout_blake3"] != blake3(raw).hexdigest()
        ):
            raise ValueError("Wrong source or layout")
        tables = doc["tables"]
        disposition = list(route(tables))
        for name, stats in output.items():
            kept = []
            for table, decision in zip(tables, disposition, strict=True):
                reasons = decision["hold_reasons"]
                if (
                    (name == "table_hold" and table["review"])
                    or (name == "page_hold" and "page_warning" in reasons)
                    or (name == "geometry" and reasons)
                ):
                    continue
                kept.append(table)
                stats["figures"] += decision["figures"]
            results, _ = compare(ref, kept)
            if name == "all":
                observed.update(results)
            for field in ("exact", "exact_n", "multiple", "wrong", "unassigned", "tables"):
                stats[field] += results[field]
    if observed != Counter(totals):
        raise ValueError("Reference counts changed")
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample", type=Path)
    parser.add_argument("run", type=Path)
    args = parser.parse_args()
    truth = json.loads((args.sample / "truth.json").read_bytes())
    raw = (args.run / "report.json").read_bytes()
    report = json.loads(raw)
    if fingerprint(truth) != TRUTH or report["truth_sha256"] != TRUTH:
        raise ValueError("Source truth mismatch")
    result = {
        "truth_sha256": TRUTH,
        "report_sha256": sha(raw),
        "policy_sha256": sha((BENCH / "record_geometry.py").read_bytes()),
        "arms": {
            a: count(args.sample, args.run / a, truth, arm["summary"]["all"])
            for a, arm in report["runs"].items()
        },
    }
    print(json.dumps(result, indent=2, sort_keys=True))
