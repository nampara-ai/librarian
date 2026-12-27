#!/usr/bin/env python3
"""One-pass grid and numeric-page review audit for exhibit_quality.py exports."""

import argparse
from collections import Counter
import json
from pathlib import Path

from compare_layouts import anchors, checked, compare, load, norm, numeric


def score(layout, truth):
    # Mirror exhibit_quality single-grid scoring. Sparse access avoids huge grid allocations.
    doc = layout["document"]
    stats = doc["stats"]
    checked(not stats["unassigned_words"] and not stats["duplicated_words"])
    checked(stats["chars_in"] == stats["chars_out"] + stats["hyphens_removed"])
    tables = [e for e in doc["elements"] if e.get("cells")]
    cells = anchors(tables[0]) if len(tables) == 1 else {}
    exact = (
        bool(cells)
        and max(r for r, _ in cells) + 1 == len(truth)
        and max(c for _, c in cells) + 1 == len(truth[0])
    )
    numeric_error = False
    for i, row in enumerate(truth):
        for j, t in enumerate(row):
            if norm(cells.get((i, j), {}).get("text", "")) != t:
                exact = False
                numeric_error |= numeric(t)
    return exact, numeric_error


def outcome(counts, key, alert, wrong):
    counts[key, "flagged_wrong" if alert else "missed_wrong"] += wrong
    counts[key, "false_alert" if alert else "quiet_correct"] += not wrong


def tally(counts, left, right, truth):
    pages = compare(left, right)["pages"]
    checked(len(pages) == 1)
    page = pages[0]
    alert = page["status"] == "human_review"
    numeric_alert = bool(page["counts"].get("numeric"))
    counts["pages"] += 1
    counts["alerts"] += alert
    counts["unassessed"] += page["status"] == "unassessed"
    counts["numeric_alerts"] += numeric_alert
    exact = []
    errors = []
    for side, layout in (("base", left), ("structure", right)):
        ok, wrong = score(layout, truth)
        exact.append(ok)
        errors.append(wrong)
        outcome(counts, side + "_any_grid_error", alert, not ok)
        outcome(counts, side + "_numeric_error", alert, wrong)
        outcome(
            counts, side + "_numeric_error_numeric_alerts_only", numeric_alert, wrong
        )
    outcome(counts, "either_numeric_error", alert, any(errors))
    counts["both_exact"] += all(exact)
    counts["base_only_exact"] += exact[0] and not exact[1]
    counts["structure_only_exact"] += exact[1] and not exact[0]
    counts["both_inexact"] += not any(exact)
    counts["both_numeric_error"] += all(errors)
    counts["shared_missed_numeric_error"] += all(errors) and not alert


def report(counts):
    out = {k: v for k, v in counts.items() if isinstance(k, str)}
    for group in sorted({k[0] for k in counts if isinstance(k, tuple)}):
        entry = {
            name: counts[group, name]
            for name in (
                "flagged_wrong",
                "missed_wrong",
                "false_alert",
                "quiet_correct",
            )
        }
        wrong = entry["flagged_wrong"] + entry["missed_wrong"]
        entry["recall"] = entry["flagged_wrong"] / wrong if wrong else None
        checked(sum(entry[k] for k in entry if k != "recall") == counts["pages"])
        out[group] = entry
    return out


def evaluate(root, truth, count):
    cases = sorted(truth.glob("*.pdf"))
    checked(len(cases) == count)
    expected = {p.stem + ".layout.json" for p in cases}
    pairs = {
        "native": ("native", "native_structure"),
        "scan": ("scans", "scan_structure"),
    }
    for pair in pairs.values():
        for name in pair:
            checked({p.name for p in (root / name).glob("*.layout.json")} == expected)
    totals = {name: Counter() for name in pairs}
    for p in cases:
        checked((root / "original" / p.name).read_bytes() == p.read_bytes())
        labels = [[norm(v) for v in row] for row in load(p.with_suffix(".json"))]
        checked(labels and labels[0] and all(len(r) == len(labels[0]) for r in labels))
        for name, pair in pairs.items():
            a, b = [load(root / d / (p.stem + ".layout.json")) for d in pair]
            tally(totals[name], a, b, labels)
    return {name: report(counts) for name, counts in totals.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exports", type=Path)
    parser.add_argument("truth", type=Path)
    parser.add_argument("--count", type=int, choices=(48, 72), default=48)
    args = parser.parse_args()
    try:
        result = evaluate(args.exports, args.truth, args.count)
    except (
        TypeError,
        ValueError,
        KeyError,
        IndexError,
        AttributeError,
        OSError,
        OverflowError,
        RecursionError,
    ):
        parser.exit(2, "Incomplete or incompatible exhibit inputs.\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
