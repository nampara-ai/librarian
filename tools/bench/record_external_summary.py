"""Summarize six aggregate pairs sharing a single reader freeze. Includes regressions."""

import argparse
import json
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path

import record_external_archive as archive
import record_external_fresh as fresh
import record_external_peer as peer
import record_external_retro as retro
import record_external_scale as scale

LOCK = fresh.LOCK | scale.LOCK | retro.LOCK | archive.LOCK
METRICS = ["logical", "physical", "figures", "logical_vs_peer"]


def summary(samples, pins):
    totals = defaultdict(Counter)
    against = defaultdict(Counter)
    n = sum(sample["issuers"] for sample in samples)
    if sorted(s["group"] for s in samples) != sorted(LOCK):
        raise ValueError("Supply one report for each issuer group")
    for sample in samples:
        if (
            sample["input_key"] != LOCK[sample["group"]]
            or sample["binaries"] != pins
            or sample["peer"] != peer.PEER
        ):
            raise ValueError("Inconsistent input key, reader or peer")
        for name in [
            "first",
            "second",
            "tablextract",
            "first_physical",
            "second_physical",
            "logical_overlap",
            "physical_overlap",
            "figures_overlap",
        ]:
            totals[name].update(sample[name])
        for reader in ["first", "second"]:
            against[reader].update(sample["against_peer"][reader])
    results = {}
    for metric in METRICS:
        if metric == "logical_vs_peer":
            change = totals["second"]["matched"] - totals["tablextract"]["matched"]
        else:
            hits = totals[metric + "_overlap"]
            change = hits["second"] - hits["first"]
        counts = {
            k: sum(s["issuer_change"][metric][k] for s in samples)
            for k in ("higher", "equal", "lower")
        }
        if sum(counts.values()) != n:
            raise ValueError("Inconsistent issuer count")
        mean = sum(s["issuer_change"][metric]["mean_issuer_pp"] * s["issuers"] for s in samples) / n
        results[metric] = {
            **counts,
            "mean_issuer_pp": mean,
            "pooled_pp": 100 * change / totals["first"]["required"],
        }
    return {
        "binaries": pins,
        "peer": peer.PEER,
        "issuers": n,
        **totals,
        "against_peer": against,
        "issuer_change": results,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", type=Path, nargs=len(LOCK))
    parser.add_argument("--first", type=Path, required=True)
    parser.add_argument("--second", type=Path, required=True)
    args = parser.parse_args()
    samples = [json.loads(p.read_bytes()) for p in args.reports]
    pins = {
        name: sha256(getattr(args, name).read_bytes()).hexdigest() for name in ("first", "second")
    }
    print(json.dumps(summary(samples, pins), indent=2))


if __name__ == "__main__":
    main()
