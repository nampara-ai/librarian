"""Grade the frozen lookup and the incoming financial projection on registered slices."""

import argparse
import hashlib
import json
import os
from collections import Counter, defaultdict
from pathlib import Path

import pipeline

ledger = pipeline.ledger
measure = pipeline.windows.measure
score = pipeline.windows.score


def run(study, root, run, export=None):
    frozen = pipeline.policy()
    manifest, answers, anchors = measure.keys(study, root)
    receipt = measure.read(run / "result/receipt.json")
    if export:
        export.mkdir(mode=0o700)
    seen = set()
    raw = hashlib.sha256()
    counts = defaultdict(Counter)
    tally = Counter()
    details = {}
    for name, _, h, doc in ledger.reader.load_data(run / "layouts", root / "pdfs"):
        rep = measure.read(run / "result/reports" / (name + ".json"))
        raw.update(bytes.fromhex(ledger.digest(rep)))
        before = ledger.build(doc, rep, h)
        stats = Counter()
        candidate, used = pipeline.select(doc, rep, h, stats)
        if export:
            with (export / (name + ".json")).open("xb") as f:
                f.write(ledger.wire(candidate))
        score.require(
            raw
            and h == rep["layout_blake3"]
            and rep == measure.read(run / "result/reports" / (name + ".json")),
            "Baseline changed",
        )
        details[name] = dict(
            stats=stats, selected=sorted(used), output=ledger.digest(candidate), pages={}
        )
        tally.update(stats)
        for pg in doc["pages"]:
            n = pg["number"]
            key = name if name in answers else f"{name}@{n}"
            score.require(
                key not in seen and doc["source_blake3"] == answers[key]["source_blake3"],
                "Source mismatch",
            )
            seen.add(key)
            pair = {}
            for arm, idx in (("incoming", before), ("checked", candidate)):
                rows = [r for r in idx["rows"] if r["page"] == n]
                res = score.grade(answers[key], anchors[key], pg["words"], rows)
                counts[arm].update(res)
                pair[arm] = dict(res)
            details[name]["pages"][key] = pair
    score.require(
        seen == answers.keys()
        and receipt["current"] == raw.hexdigest()
        and frozen == pipeline.policy(),
        "Study changed",
    )
    return dict(
        study=study,
        policy=frozen,
        manifest=ledger.digest(manifest),
        projection=receipt["current"],
        details=details,
        counts=counts,
        stats=tally,
        script=ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    os.umask(0o077)
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("study")
    ap.add_argument("root", type=Path)
    ap.add_argument("run", type=Path)
    ap.add_argument("--export", type=Path)
    print(json.dumps(run(**vars(ap.parse_args())), sort_keys=True, indent=2))
