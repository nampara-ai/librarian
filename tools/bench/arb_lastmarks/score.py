"""Measure same-position sign ownership across physically shifted row borders."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from arb_adverse.score import audit, exact_slots, polarity, require, sha, targets  # noqa: E402

LOCK = "674949fc28534576ccfc0a4116f6ceac5066efc88d88b1ea7807822806e2fb58"


def trial(root):
    raw = (root / "key.json").read_bytes()
    require(sha(raw) == LOCK, "Key mismatch")
    docs = json.loads(raw)
    for k, d in docs.items():
        require(
            blake3((root / "pdfs" / (k + ".pdf")).read_bytes()).hexdigest() == d["source_blake3"],
            "Document mismatch",
        )
    return docs


def paired(docs, hits):
    by = defaultdict(dict)
    for name, d in docs.items():
        by[d["design"], d["rule"], d["case"]][d["side"]] = name
    out = defaultdict(Counter)
    for (_, _, case), s in by.items():
        a, b = s["upper"], s["lower"]
        left, right = targets(docs[a]), targets(docs[b])
        require(left.keys() == right.keys(), "Changed cell set")
        for pos, t in left.items():
            change = t["negative"] != right[pos]["negative"]
            group = ("inline" if case == "inline" else "static") + (
                "_flip" if change else "_stable"
            )
            u, v = pos in hits[a], pos in hits[b]
            out[group].update(
                slots=1,
                both_exact=int(u and v),
                upper_only=int(u and not v),
                lower_only=int(v and not u),
                neither_exact=int(not u and not v),
            )
    return out


def score(root, layouts, reports):
    docs = trial(root)
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {n + suffix for n in docs},
            "Unexpected files",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    rows = list(map(json.loads, log.splitlines()))
    receipts = {r["name"]: r for r in rows}
    require(receipts.keys() == docs.keys() and len(receipts) == len(rows), "Bad log")
    total = Counter()
    groups = {k: defaultdict(Counter) for k in ("case", "rule", "design", "side")}
    manifest = {}
    exact = {}
    for name, d in sorted(docs.items()):
        raw = (layouts / (name + ".layout.json")).read_bytes()
        output = (reports / (name + ".json")).read_bytes()
        report = json.loads(output)
        receipt = receipts[name]
        require(
            not receipt["result"].get("already_parsed") and not receipt["result"].get("note"),
            "Reused parse",
        )
        layout = audit(d, raw, report, receipt)
        require(
            report["layout_blake3"] == receipt["result"]["layout_blake3"],
            "Projection layout changed",
        )
        counts = polarity(d, layout, report)
        exact[name], _ = exact_slots(d, layout, report)
        require(len(exact[name]) == counts["strict_exact"], "Strict count disagreement")
        counts.update(
            abstentions=counts["negative_unclaimed"] + counts["positive_unclaimed"],
            unmatched_emissions=counts["emitted"] - counts["strict_exact"],
        )
        total.update(counts)
        for k in groups:
            groups[k][d[k]].update(counts)
        manifest[name] = sha(raw), sha(output)
    return dict(
        total=total,
        key_sha256=LOCK,
        results_sha256=sha(json.dumps(manifest, sort_keys=True).encode()),
        log_sha256=sha(log),
        scorer_sha256=sha(Path(__file__).read_bytes()),
        twins=paired(docs, exact),
        **{"by_" + k: g for k, g in groups.items()},
    )


if __name__ == "__main__":
    print(json.dumps(score(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
