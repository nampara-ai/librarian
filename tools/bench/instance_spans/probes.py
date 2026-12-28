"""Erase parent pointers on paired utility schedules and verify ambiguity vetoes."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

from measure import LOCKS, polarity, require, run, sha, spans


def check(layouts, reports, keyfile):
    summary = run(layouts, reports, keyfile)
    require(
        sha(keyfile.read_bytes()) in LOCKS
        and summary["prior"]["strict_exact"] == summary["prior"]["targets"],
        "Invalid starting assignments",
    )
    result = Counter()
    for stem, truth in json.loads(keyfile.read_bytes()).items():
        doc = json.loads((layouts / (stem + ".layout.json")).read_bytes())
        source = json.loads((reports / (stem + ".json")).read_bytes())
        approved = source["tables"][0]
        n = len(approved["columns"])
        require(n == 6, "Expected utility set")
        levels = {path[0] for path in approved["columns"]}
        # Erase every nonempty subset. Preserving path integrity in
        # unresolved reports avoids accidental coverage by the scorer.
        for mask in range(1, 1 << n):
            broken = deepcopy(approved)
            remaining = set()
            for j, path in enumerate(broken["columns"]):
                if (mask >> j) & 1:
                    path.pop(0)
                    broken["header_word_ids"][j].pop(0)
                else:
                    remaining.add(path[0])
            report = spans.bridge.reader.project(
                doc, complete_paths=True, extract=lambda _, t=broken: ([t], None)
            )
            report.update({k: source[k] for k in ("source_blake3", "layout_blake3", "mode")})
            updated = spans.adjust(doc, report, Counter())
            if remaining != levels:
                require(updated == report, "Incorrect promotion without corroboration")
                result["unsupported_unchanged"] += 1
                continue
            score = polarity(truth, doc, updated)
            require(
                score["strict_exact"] == score["targets"] and score["emitted"] == score["targets"],
                "Synthetic recovery failed",
            )
            require(
                updated["tables"][0]["header_word_ids"] == approved["header_word_ids"],
                "Path identity",
            )
            require(updated["tables"][0]["rows"] == approved["rows"], "Amount rewrite")
            result["complete_recoveries"] += 1
        # An existing conflicting assignment must veto a span proposal.
        for j, path in enumerate(approved["columns"]):
            other = next(k for k, q in enumerate(approved["columns"]) if q[0] != path[0])
            crossed = deepcopy(approved)
            for key in ("columns", "header_word_ids"):
                crossed[key][j][0] = approved[key][other][0]
            require(spans.centered(doc["pages"][0], crossed) is None, "Overrode conflict")
            result["conflict_vetoes"] += 1
    return dict(
        stats=result, reader=summary["reader"], artifacts=summary["artifacts"], key=summary["key"]
    )


if __name__ == "__main__":
    print(json.dumps(check(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
