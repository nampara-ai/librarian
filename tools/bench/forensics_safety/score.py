"""Apply the frozen sign attribution and numeric-core diagnostics to the new panel."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_sign_check.score import audit, polarity, require, sha  # noqa: E402

LOCK = "7f658a2713a6e5fb98b3bdf8ae3cb3e4e8f2b5d8df0a8343c93b32cb0b463438"


def trial(root):
    data = (root / "key.json").read_bytes()
    require(sha(data) == LOCK, "Invalid trial")
    key = json.loads(data)
    for stem, doc in key.items():
        require(
            blake3((root / "pdfs" / (stem + ".pdf")).read_bytes()).hexdigest()
            == doc["source_blake3"],
            "PDF changed",
        )
    return key


def score(root, layouts, reports):
    key = trial(root)
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {s + suffix for s in key},
            "Unexpected files",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    rows = list(map(json.loads, log.splitlines()))
    receipts = {r["name"]: r for r in rows}
    require(len(receipts) == len(rows) and set(receipts) == set(key), "Incomplete parse receipts")
    manifest = {}
    groups = {k: defaultdict(Counter) for k in ("rule", "case", "design")}
    pairs = defaultdict(Counter)
    total = Counter()
    for name, doc in sorted(key.items()):
        raw = (layouts / (name + ".layout.json")).read_bytes()
        output = (reports / (name + ".json")).read_bytes()
        manifest[name] = (sha(raw), sha(output))
        report = json.loads(output)
        layout = audit(doc, raw, report, receipts[name])
        measurements = polarity(doc, layout, report)
        total.update(measurements)
        for k, v in groups.items():
            v[doc[k]].update(measurements)
        pairs[doc["case"] + "_" + doc["rule"]].update(measurements)
    return dict(
        key_sha256=LOCK,
        results_sha256=sha(json.dumps(manifest, sort_keys=True).encode()),
        log_sha256=sha(log),
        scorer_sha256=sha(Path(__file__).read_bytes()),
        total=total,
        by_case=groups["case"],
        by_rule=groups["rule"],
        by_design=groups["design"],
        by_pair=pairs,
    )


if __name__ == "__main__":
    print(json.dumps(score(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
