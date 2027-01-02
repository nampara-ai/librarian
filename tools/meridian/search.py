"""Select an independently validated set of readers on a development manifest."""

import argparse
import json
from pathlib import Path

if __package__:
    from .selection import rows_for, train
else:
    from selection import rows_for, train


# Engineering priors, independent of any test item. One cost unit is the small model.
COSTS = {
    "small": 1,
    "tiny": 0.3,
    "english": 0.5,
    "medium": 4,
    "edge": 1,
    "contrast": 1,
    "wide": 1.2,
    "ar": 9,
    "ctc": 4,
}


def search(folder, source, names):
    labels = [json.loads(x) for x in source.read_text().splitlines()]
    rows = rows_for(folder, names)
    trials = {}

    def assess(group):
        nameset = tuple(sorted(group))
        if nameset in trials:
            return trials[nameset]
        ids = [names.index(name) for name in nameset]
        subset = [[row[k] for k in ids] for row in rows]
        policy, metrics = train(subset, labels, list(nameset))
        cost = sum(COSTS[n] for n in nameset)
        chosen = metrics["chosen"]
        score = chosen["casefold_exact"] - 0.05 * chosen["char_errors"] - 0.20 * cost
        result = {"policy": policy, "data": metrics, "value": score}
        trials[nameset] = result
        print(nameset, chosen, round(score, 2), flush=True)
        return result

    base = []
    for _ in range(min(6, len(names))):
        candidate = max(
            (assess(base + [n]) for n in names if n not in base), key=lambda r: r["value"]
        )
        if base and candidate["value"] <= assess(base)["value"]:
            break
        base = candidate["policy"]["experts"]
    assess(names)
    if {"small", "medium", "tiny"} <= set(names):
        assess(["small", "medium", "tiny"])
    return max(trials.values(), key=lambda r: r["value"]), list(trials.values())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder", type=Path)
    p.add_argument("source", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("experts", nargs="+", choices=list(COSTS))
    args = p.parse_args()
    if len(set(args.experts)) != len(args.experts):
        p.error("readers must be distinct")
    best, report = search(args.folder, args.source, args.experts)
    args.output.mkdir(parents=True)
    (args.output / "policy.json").write_text(json.dumps(best["policy"], indent=2))
    (args.output / "trials.json").write_text(json.dumps(report, indent=2))
    print("Selected", best["policy"]["experts"], best["data"]["chosen"], flush=True)


if __name__ == "__main__":
    main()
