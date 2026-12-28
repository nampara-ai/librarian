"""Match unaltered decimal bodies across six sign presentations."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from arb_adverse.score import audit, exact_slots, polarity, require, sha, targets  # noqa: E402

LOCK = "5eff4bbd522a8b4ce545ffa6646b81832978773ee6d3e109373880544b64c0ab"


def trial(root):
    raw = (root / "key.json").read_bytes()
    require(sha(raw) == LOCK, "Changed key")
    key = json.loads(raw)
    for name, d in key.items():
        require(
            blake3((root / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == d["source_blake3"],
            "Changed PDF",
        )
    return key


def matched(key, exact):
    renders = defaultdict(dict)
    for name, d in key.items():
        family = (d["design"], d["rule"])
        require(d["case"] not in renders[family], "Duplicate case")
        renders[family][d["case"]] = name
    by_case = defaultdict(Counter)
    common = Counter()
    for group in renders.values():
        require(len(group) == 6, "Missing case")
        control = group["inline"]
        for pos, truth in targets(key[control]).items():
            hits = {k for k, name in group.items() if pos in exact[name]}
            common.update(positions=1, all_exact=int(len(hits) == 6), no_exact=int(not hits))
            for k in group:
                if k == "inline":
                    continue
                c = by_case[k]
                c.update(
                    positions=1,
                    retained=int("inline" in hits and k in hits),
                    lost=int("inline" in hits and k not in hits),
                    gained=int("inline" not in hits and k in hits),
                    neither=int(k not in hits and "inline" not in hits),
                )
                if truth["negative"] and k != "unsigned":
                    c.update(
                        negative_positions=1,
                        negative_both=int(k in hits and "inline" in hits),
                    )
    return dict(all_six=common, against_inline=by_case)


def score(root, layouts, reports):
    key = trial(root)
    for folder, suffix in (
        (root / "pdfs", ".pdf"),
        (layouts, ".layout.json"),
        (reports, ".json"),
    ):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {n + suffix for n in key},
            "Unexpected files",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    rows = list(map(json.loads, log.splitlines()))
    receipts = {r["name"]: r for r in rows}
    require(receipts.keys() == key.keys() and len(receipts) == len(rows), "Bad log")
    total = Counter()
    groups = {k: defaultdict(Counter) for k in ("case", "rule", "design")}
    manifest = {}
    exact = {}
    for name, d in sorted(key.items()):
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
        for k, mask in (("explicit_plus", "+"), ("currency", "$")):
            subset = {pos for pos, a in targets(d).items() if mask in a["printed"]}
            counts[k + "_targets"] = len(subset)
            counts[k + "_strict_exact"] = len(subset & exact[name])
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
        matched=matched(key, exact),
        **{"by_" + k: g for k, g in groups.items()},
    )


if __name__ == "__main__":
    print(json.dumps(score(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
