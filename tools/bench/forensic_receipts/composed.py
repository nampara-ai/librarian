"""Exercise the full research selection path on both sources of the ten census controls."""

import argparse
import json
from collections import Counter
from pathlib import Path

import census_trial as trial
import pipeline


def run(controls, native):
    panels = {}
    totals = {arm: Counter() for arm in ("direct", "native")}
    for case in trial.CASES:
        payload = (controls / "census/measured" / (case + ".pdf")).read_bytes()
        doc, expected = trial.source(payload, case)
        h = trial.blake3(trial.ledger.wire(doc)).hexdigest()
        tag = case.replace("_", "")
        raw = (native / "layouts" / (tag + ".layout.json")).read_bytes()
        layout = json.loads(raw)
        rep = json.loads((native / "result" / "reports" / (tag + ".json")).read_bytes())
        if layout["source_blake3"] != doc["source_blake3"]:
            raise ValueError("Mismatched source")
        panels[case] = dict(source=doc["source_blake3"])
        for arm, view, proposal, digest in [
            ("direct", doc, trial.direct(doc, h), h),
            ("native", layout, rep, trial.blake3(raw).hexdigest()),
        ]:
            idx, _ = pipeline.select(view, proposal, digest, Counter())
            score = trial.score(idx, expected, pipeline.lookup)
            panels[case][arm] = score
            totals[arm].update(score["counts"])
    return dict(
        script=trial.ledger.reader.sha(Path(__file__)),
        policy=pipeline.policy(),
        panels=panels,
        totals=totals,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("--controls", "--native"):
        parser.add_argument(arg, type=Path, required=True)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
