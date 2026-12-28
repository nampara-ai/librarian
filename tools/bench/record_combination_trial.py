"""Replay the supplementary evidence envelope over the locked magnitude trial.

The comparison is post hoc. Keep the primary publication files unchanged.
"""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

from record_evidence import combine
from record_magnitude.magnitude_score import assess, ordinary


def digest(data):
    return hashlib.sha256(data).hexdigest()


def trial(truth, run):
    study = Path(__file__).parent / "record_magnitude"
    prior = json.loads((study / "results.json").read_bytes())
    data = truth.read_bytes()
    if digest(data) != prior["pins"]["truth"]:
        raise ValueError("Original control inputs required")
    out = {}
    for doc in json.loads(data):
        key = doc["id"]
        report = (run / f"{key}.records.json").read_bytes()
        if digest(report) != prior["cases"][key]["records_sha256"]:
            raise ValueError("Unrecognized original report")
        raw = json.loads(report)
        bundle = combine(raw)
        added = bundle["additional_observations"]
        stats = assess(doc, raw, [*ordinary(raw), *added])
        if raw != json.loads(report):
            raise ValueError("Input was modified")
        totals = out.setdefault(doc["family"], Counter())
        totals.update(
            facts=stats["facts"],
            tables=1,
            agreements=bundle["agreements"],
            held=len(bundle["held"]),
            additional_observations=len(added),
            ordinary_tp=stats["figures_numeric_tp"],
            ordinary_fp=stats["figures_numeric_fp"],
            combined_tp=stats["experiment_numeric_tp"],
            combined_fp=stats["experiment_numeric_fp"],
            combined_fn=stats["experiment_numeric_fn"],
            combined_exact_tables=stats["experiment_numeric_perfect_tables"],
            ordinary_lost=stats.get("numeric_figures_only", 0),
        )
    return out


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("truth", type=Path)
    p.add_argument("run", type=Path)
    args = p.parse_args()
    print(json.dumps(trial(args.truth, args.run), sort_keys=True, indent=2))
