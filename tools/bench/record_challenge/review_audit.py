"""Exploratory table-level review audit, designed after seeing results. Outside the locked study."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from assess import evaluate
from blake3 import blake3
from create import sha
from verify import check_files


def audit(arm, expected, truth):
    evidence = (arm / "evidence.json").read_bytes()
    if sha(evidence) != expected["evidence_sha256"]:
        raise ValueError("Receipt manifest changed")
    pins = json.loads(evidence)
    buckets = defaultdict(Counter)
    total = Counter()
    for k, meta in truth["pages"].items():
        spec = truth["designs"][meta["case"]]
        layout = (arm / "layout" / (k + ".layout.json")).read_bytes()
        raw = (arm / "records" / (k + ".json")).read_bytes()
        source, digest, records = pins[k]
        if (blake3(layout).hexdigest(), sha(raw)) != (digest, records):
            raise ValueError("Artifact changed")
        report = json.loads(raw)
        if report["source_blake3"] != source:
            raise ValueError("Source mismatch")
        tables = report["tables"]
        words = json.loads(layout)["pages"][0]["words"]
        seen = set()
        for table in tables:
            c, states = evaluate(spec, words, [table])
            claims = {i for i, s in states.items() if s != "omitted"}
            if seen.intersection(claims):
                raise ValueError("Cross-table conflict would prevent attribution")
            seen.update(claims)
            key = (
                "has_warning"
                if table["review"]
                else "sibling_only"
                if any(t["review"] for t in tables)
                else "no_warning_on_page"
            )
            for target in (buckets[key], buckets[meta["case"] + "_" + key]):
                target["tables"] += 1
                target["tables_with_wrong_owner"] += int(c["wrong_owner"] > 0)
                for field in (
                    "exact",
                    "wrong_owner",
                    "wrong_value",
                    "incomplete",
                    "emitted_figures",
                    "untraced_figures",
                ):
                    target[field] += c[field]
                    if target is buckets[key]:
                        total[field] += c[field]
    if any(n != expected["all"][k] for k, n in total.items()):
        raise ValueError("Audit totals inconsistent")
    return buckets


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("work", type=Path)
    p.add_argument("corpus", type=Path)
    args = p.parse_args()
    report = (args.work / "report.json").read_bytes()
    data = json.loads(report)
    truth = check_files(args.corpus, data["truth_sha256"])
    out = {
        "scope": "Exploratory table review audit after scoring. Routing and source omissions excluded.",
        "report_sha256": sha(report),
        "arms": {
            arm: audit(args.work / arm, expected, truth) for arm, expected in data["arms"].items()
        },
    }
    print(json.dumps(out, indent=2, sort_keys=True))
