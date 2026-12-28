"""Summarize the two prespecified review dispositions after review_audit.py."""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

OUTCOMES = ("exact", "wrong_owner", "wrong_value", "incomplete")


def require(condition):
    if not condition:
        raise ValueError("Inconsistent evidence or overlapping claims, inspect the private run")


def summarize(counts, targets):
    claimed = counts["emitted_figures"]
    require(claimed == sum(counts[k] for k in OUTCOMES))
    return {
        "released": claimed,
        **{k: counts[k] for k in OUTCOMES},
        "precision": counts["exact"] / claimed if claimed else None,
        "coverage": counts["exact"] / targets,
    }


def compare(results, groups):
    for key in ("flag_duplicate", "flag_mixed_amount", "untraced_figures"):
        require(results.get(key, 0) == 0)
    own, sibling, quiet = (
        Counter(groups.get(k, {})) for k in ("has_warning", "sibling_only", "no_warning_on_page")
    )
    total = own + sibling + quiet
    for key in ("emitted_figures", *OUTCOMES):
        require(total[key] == results[key])
    targets = results["targets"]
    require(targets == total["emitted_figures"] + results["omitted"])
    return {
        "targets": targets,
        "omitted": results["omitted"],
        "table_hold": summarize(quiet + sibling, targets),
        "page_hold": summarize(quiet, targets),
        "additional_review": {k: sibling[k] for k in ("tables", "emitted_figures", *OUTCOMES)},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("audit", type=Path)
    args = parser.parse_args()
    report, audit = args.report.read_bytes(), args.audit.read_bytes()
    recorded, review = json.loads(report), json.loads(audit)
    require(hashlib.sha256(report).hexdigest() == review["report_sha256"])
    require(recorded["arms"].keys() == review["arms"].keys())
    result = {
        "audit_sha256": hashlib.sha256(audit).hexdigest(),
        "report_sha256": review["report_sha256"],
        "arms": {
            arm: compare(data["all"], review["arms"][arm]) for arm, data in recorded["arms"].items()
        },
    }
    print(json.dumps(result, indent=2, sort_keys=True, allow_nan=False))


if __name__ == "__main__":
    main()
