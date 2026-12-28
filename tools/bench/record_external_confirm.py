"""Whole-issuer summary for the two separately locked final groups."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path
from unittest.mock import patch

import record_external as primary
import record_external_fresh as fresh
import record_external_pair as paired
import record_external_scale as scale


def register(group):
    primary.SCALE = "6"
    (scale if group in scale.GROUPS else fresh).register()


def reference(group, work):
    register(group)
    truth = primary.checked(work / group, group)
    stats = Counter()
    for facts in truth.values():
        keys = [(f["label"], f["section"].rstrip(":"), tuple(f["path"])) for f in facts]
        counts = Counter(keys)
        n = sum(v for v in counts.values() if v > 1)
        stats.update(
            tables=1,
            eligible=len(facts),
            duplicate_reference_keys=sum(v > 1 for v in counts.values()),
            duplicate_reference_fields=n,
            tables_with_duplicates=int(n > 0),
            max_logical=len(facts) - n,
            max_logical_tables=int(n == 0),
        )
    return stats


def combine(samples, blocks, work):
    base = samples[0]
    if any(
        s["binaries"] != base["binaries"] or s["peer"] != base["peer"] or s["seed"] != paired.SEED
        for s in samples
    ):
        raise ValueError("Mismatched run identities")
    if sum(s["issuers"] for s in samples) != len(blocks):
        raise ValueError("Issuer overlap or missing issuer results")
    metrics = ["logical", "physical", "figures", "logical_vs_peer"]
    result = {
        "groups": [s["group"] for s in samples],
        "binaries": base["binaries"],
        "peer": base["peer"],
        "seed": paired.SEED,
        "issuers": len(blocks),
        "issuer_change": {m: paired.issuer_delta(blocks, m) for m in metrics},
    }
    stats = defaultdict(Counter)
    peer = defaultdict(Counter)
    refs = {}
    for s in samples:
        group = s["group"]
        refs[group] = reference(group, work)
        if s["input_key"] != primary.LOCK[group]:
            raise ValueError("Input mismatch")
        stats["reference"].update(refs[group])
        for k in [
            "first",
            "second",
            "tablextract",
            "first_physical",
            "second_physical",
            "logical_overlap",
            "physical_overlap",
            "figures_overlap",
        ]:
            stats[k].update(s[k])
        for k in ["first", "second"]:
            peer[k].update(s["against_peer"][k])
    for m in metrics:
        if m == "logical_vs_peer":
            diff = stats["second"]["matched"] - stats["tablextract"]["matched"]
        else:
            record = stats[m + "_overlap"]
            diff = record["second"] - record["first"]
        if sum(r[m] for r in blocks.values()) != diff:
            raise ValueError("Unpaired field summary")
    if sum(r["eligible"] for r in blocks.values()) != stats["reference"]["eligible"]:
        raise ValueError("Incorrect total")
    return {**result, **stats, "against_peer": peer, "group_reference": refs}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, default=Path("."))
    for flag in ["peer", "first", "second"]:
        parser.add_argument("--" + flag, type=Path, required=True)
    args = parser.parse_args()
    samples = []
    blocks = {}
    original = paired.issuer_delta

    def capture(issuers, metric):
        # Read the same issuer totals passed to the stock summary function.
        # Do not change field matching, summary computation or sample selection.
        if metric == "logical":
            blocks.update(issuers)
        return original(issuers, metric)

    with patch.object(paired, "issuer_delta", capture):
        for group in ["spruce", "thousand"]:
            register(group)
            args.group = group
            samples.append(paired.compare(args))
    print(json.dumps(combine(samples, blocks, args.work), indent=2))


if __name__ == "__main__":
    main()
