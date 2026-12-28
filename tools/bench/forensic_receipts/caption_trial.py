"""Paired lookup on immutable native reports, with a pre-registered trial evaluator."""

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

import caption

pipeline = caption.pipeline
ledger = pipeline.ledger
BENCH = Path(__file__).resolve().parent.parent
sha = ledger.reader.sha


def run(study, root, native, original):
    folder = BENCH / ("instance_" + study)
    sys.path.insert(0, str(folder))
    import probe

    before = json.loads(original.read_bytes())
    if probe.run(root, native) != before:
        raise ValueError("Initial decision changed")
    select = pipeline.select
    changed = []

    def guarded(doc, rep, h, stats):
        idx, used = caption.select(doc, rep, h, stats)
        baseline, base_pages = select(doc, rep, h, Counter())
        if idx != baseline:
            if (
                idx["rows"] != baseline["rows"]
                or used != base_pages
                or {k: v for k, v in idx.items() if k != "tables"}
                != {k: v for k, v in baseline.items() if k != "tables"}
            ):
                raise ValueError("Non-caption change")
            changed.append(doc["source_blake3"])
        return idx, used

    # The scorer accepts no selection parameter. Replace the local module
    # reference for this call, leaving the underlying policy source untouched.
    class Candidate:
        def __getattr__(self, k):
            return guarded if k == "select" else getattr(pipeline, k)

    if probe.pipeline is not pipeline:
        raise ValueError("Unexpected evaluator")
    try:
        probe.pipeline = Candidate()
        after = probe.run(root, native)
    finally:
        probe.pipeline = pipeline
    if (
        after["projection"] != before["projection"]
        or after["counts"]["incoming"] != before["counts"]["incoming"]
    ):
        raise ValueError("Baseline changed")
    return dict(
        study=study,
        baseline=sha(original),
        projection=before["projection"],
        changed=changed,
        selector=sha(Path(caption.__file__)),
        evaluator=sha(Path(probe.__file__)),
        script=sha(Path(__file__)),
        selected=after["counts"]["selected"],
        cases={k: v["selected"] for k, v in after["details"].items()},
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("study", choices=["receiptscale", "receiptguard"])
    for arg in ("root", "native", "original"):
        cli.add_argument(arg, type=Path)
    print(json.dumps(run(**vars(cli.parse_args())), indent=2, sort_keys=True))
