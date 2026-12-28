"""Evaluate the frozen geometry hold policy against private one-page records."""

import argparse
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path[:0] = [str(BENCH), str(BENCH / "record_challenge")]

from assess import evaluate  # noqa: E402
from record_geometry import route  # noqa: E402
from review_audit import audit  # noqa: E402
from verify import check_files  # noqa: E402

OUTCOMES = ("exact", "incomplete", "wrong_value", "wrong_owner")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def checked(ok):
    if not ok:
        raise ValueError("Cannot reconcile projection with pinned reference")


def score(folder, truth, details):
    # Full digest validation, cross-table overlap and ownership accounting.
    audit(folder, details, truth)
    total = details["all"]
    for key in ("flag_duplicate", "flag_mixed_amount", "untraced_figures"):
        checked(total.get(key, 0) == 0)
    held = Counter()
    passed = Counter()
    prior = Counter()
    reasons = Counter()
    for k, meta in truth["pages"].items():
        spec = truth["designs"][meta["case"]]
        words = json.loads((folder / "layout" / (k + ".layout.json")).read_bytes())["pages"][0][
            "words"
        ]
        tables = json.loads((folder / "records" / (k + ".json")).read_bytes())["tables"]
        for table, decision in zip(tables, route(tables), strict=True):
            verdict = decision["hold_reasons"]
            if "page_warning" in verdict:
                group = prior
            elif verdict:
                group = held
                reasons.update(verdict)
            else:
                group = passed
            counts, _ = evaluate(spec, words, [table])
            checked(sum(counts[key] for key in OUTCOMES) == decision["figures"])
            group.update({key: counts[key] for key in OUTCOMES})
            group.update(tables=1, figures=decision["figures"])
    combined = prior + held + passed
    checked(combined["figures"] == total["emitted_figures"])
    checked(combined["figures"] + total["omitted"] == total["targets"])
    checked(all(combined[key] == total[key] for key in OUTCOMES))
    return {
        "targets": total["targets"],
        "omitted": total["omitted"],
        "page_hold": prior,
        "additional_hold": held,
        "remaining": passed,
        "additional_table_reasons_overlapping": reasons,
        "precision": passed["exact"] / passed["figures"] if passed["figures"] else None,
        "coverage": passed["exact"] / total["targets"] if total["targets"] else None,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("--corpus", type=Path)
    args = parser.parse_args()
    path = args.work / "report.json"
    data = json.loads(path.read_bytes())
    truth = check_files(args.corpus or args.work / "corpus", data["truth_sha256"])
    checks = [Path(__file__), BENCH / "record_geometry.py"]
    checks.extend(sorted((BENCH / "record_challenge").glob("*.py")))
    out = {
        "code_sha256": {p.name: digest(p) for p in checks},
        "report_sha256": digest(path),
        "arms": {
            key: score(args.work / key, truth, details) for key, details in data["arms"].items()
        },
    }
    print(json.dumps(out, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
