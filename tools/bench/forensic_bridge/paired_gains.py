"""Pair exact outcomes by authored slot on the frozen single-page sign panels."""

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_counter import score as counter  # noqa: E402
from forensics_safety import score as safety  # noqa: E402
from forensics_sign_check.score import inside, ownership, require, targets  # noqa: E402


def exact_slots(doc, layout, report):
    # The frozen scorer first checks unique, complete evidence, printed value,
    # sign, label and each ordered header level. Apply its additional numeric
    # core multiplicity veto even when another claim cites a partial word set.
    _, _, exact = ownership(doc, layout, report)
    words = layout["pages"][0]["words"]
    digits = {i for i, w in enumerate(words) if any(c.isdigit() for c in w["text"])}
    uses = Counter(
        frozenset(digits.intersection(ids))
        for table in report["tables"]
        for row in table["rows"]
        for v, ids in zip(row["values"], row["word_ids"], strict=True)
        if v is not None
    )
    multiplicity = {}
    for pos, cell in targets(doc).items():
        core = frozenset(inside(words, cell["box"]) & digits)
        multiplicity[pos] = uses[core] if core else 0
    return {pos for pos in exact if multiplicity[pos] == 1}, multiplicity


def paired(scope, before, after):
    return dict(
        targets=len(scope),
        prior=len(before & scope),
        current=len(after & scope),
        retained=len(scope & before & after),
        gained=len((scope & after) - before),
        lost=len((scope & before) - after),
        neither=len(scope - before - after),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("panel", choices=["safety", "counter"])
    for name in ("root", "layouts", "run"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    scorer = {"safety": safety, "counter": counter}[args.panel]
    key = scorer.trial(args.root)
    docs = {name: json.loads((args.layouts / (name + ".layout.json")).read_bytes()) for name in key}
    all_slots = {(name, pos) for name, doc in key.items() for pos in targets(doc)}
    negative = {
        (name, pos) for name, doc in key.items() for pos, c in targets(doc).items() if c["negative"]
    }
    exact = {}
    bridge_counts = {}
    fingerprints = {}
    for arm in ("guarded", "peer", "bridge"):
        result = scorer.score(args.root, args.layouts, args.run / arm)
        require(
            result == json.loads((args.run / (arm + ".json")).read_bytes()),
            "Arm receipt mismatch",
        )
        fingerprints[arm] = result["results_sha256"]
        selected = set()
        for name, doc in key.items():
            report = json.loads((args.run / arm / (name + ".json")).read_bytes())
            ids, counts = exact_slots(doc, docs[name], report)
            selected.update((name, pos) for pos in ids)
            if arm == "bridge":
                bridge_counts.update({(name, pos): v for pos, v in counts.items()})
        require(len(selected) == result["total"]["strict_exact"], "Exact mismatch")
        require(
            len(selected & negative) == result["total"]["negative_strict_exact"],
            "Sign mismatch",
        )
        exact[arm] = selected
    gains = {
        arm: {
            k: paired(scope, exact[arm], exact["bridge"])
            for k, scope in (("all", all_slots), ("negative", negative))
        }
        for arm in ("guarded", "peer")
    }
    for arm in gains:
        lost = exact[arm] - exact["bridge"]
        gains[arm]["lost_by_design"] = Counter(key[name]["design"] for name, _ in lost)
        gains[arm]["lost_by_case"] = Counter(key[name]["case"] for name, _ in lost)
        gains[arm]["lost_by_rule"] = Counter(key[name]["rule"] for name, _ in lost)
        gains[arm]["lost_by_bridge_digit_core_claim_count"] = Counter(
            bridge_counts[i] for i in lost
        )
    print(
        json.dumps(
            dict(
                panel=args.panel,
                key_sha256=scorer.LOCK,
                results_sha256=fingerprints,
                against_bridge=gains,
            ),
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
