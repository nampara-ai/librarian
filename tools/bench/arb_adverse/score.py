"""Score both sides of a matched border intervention using the shared strict endpoint."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_bridge.paired_gains import exact_slots  # noqa: E402
from forensics_sign_check.score import audit, polarity, require, sha, targets  # noqa: E402

LOCK = "f4900ae877511ebff55e0c7a9485707ccd6b9b51abc526033dc5280e7a0c76d5"


def trial(root):
    payload = (root / "key.json").read_bytes()
    require(sha(payload) == LOCK, "Changed challenge manifest")
    docs = json.loads(payload)
    for name, doc in docs.items():
        require(
            blake3((root / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == doc["source_blake3"],
            "Changed PDF",
        )
    return docs


def paired(key, results):
    """Compare same-slot strict decisions from the two separately scored renditions."""
    cases = defaultdict(dict)
    for name, doc in key.items():
        case = doc["design"], doc["rule"], doc["case"]
        require(doc["side"] not in cases[case], "Duplicate side")
        cases[case][doc["side"]] = name
    changes = defaultdict(Counter)
    for siblings in cases.values():
        require(set(siblings) == {"first", "second"}, "Missing sibling")
        first, second = siblings["first"], siblings["second"]
        a, b = targets(key[first]), targets(key[second])
        require(a.keys() == b.keys(), "Missing twin target")
        for pos in a:
            flip = a[pos]["negative"] != b[pos]["negative"]
            rename = a[pos]["path"] != b[pos]["path"]
            require(not flip or not rename, "Overlapping interventions")
            kind = "sign" if flip else "parent" if rename else "stable"
            lhit, rhit = pos in results[first], pos in results[second]
            changes[kind].update(
                slots=1,
                both_exact=int(lhit and rhit),
                first_only=int(lhit and not rhit),
                second_only=int(rhit and not lhit),
                neither_exact=int(not lhit and not rhit),
            )
    return changes


def score(root, layouts, reports):
    key = trial(root)
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {k + suffix for k in key},
            "Changed file set",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    rows = list(map(json.loads, log.splitlines()))
    receipts = {r["name"]: r for r in rows}
    require(len(receipts) == len(rows) and receipts.keys() == key.keys(), "Changed log")
    total = Counter()
    groups = {k: defaultdict(Counter) for k in ("rule", "case", "design", "side")}
    manifest = {}
    exact = {}
    for name, doc in sorted(key.items()):
        raw = (layouts / (name + ".layout.json")).read_bytes()
        output = (reports / (name + ".json")).read_bytes()
        receipt = receipts[name]
        require(
            not receipt["result"].get("already_parsed") and not receipt["result"].get("note"),
            "Reused input",
        )
        layout = audit(doc, raw, json.loads(output), receipt)
        report = json.loads(output)
        require(
            report.get("layout_blake3") == receipt["result"]["layout_blake3"],
            "Projection for a different layout",
        )
        counts = polarity(doc, layout, report)
        exact[name], _ = exact_slots(doc, layout, report)
        require(len(exact[name]) == counts["strict_exact"], "Strict count disagreement")
        counts.update(
            abstentions=counts["negative_unclaimed"] + counts["positive_unclaimed"],
            unmatched_emissions=counts["emitted"] - counts["strict_exact"],
        )
        total.update(counts)
        for k, g in groups.items():
            g[doc[k]].update(counts)
        manifest[name] = sha(raw), sha(output)
    matched = paired(key, exact)
    require(sum(c["slots"] for c in matched.values()) * 2 == total["targets"], "Broken denominator")
    return dict(
        total=total,
        twins=matched,
        key_sha256=LOCK,
        results_sha256=sha(json.dumps(manifest, sort_keys=True).encode()),
        log_sha256=sha(log),
        scorer_sha256=sha(Path(__file__).read_bytes()),
        **{"by_" + k: g for k, g in groups.items()},
    )


if __name__ == "__main__":
    print(json.dumps(score(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
