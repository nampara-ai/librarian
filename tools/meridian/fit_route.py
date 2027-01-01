"""Learn an early-exit schedule on grouped development data for the frozen voter."""

import argparse
import hashlib
import json
import math
from collections import Counter
from pathlib import Path

import numpy as np

if __package__:
    from .adaptive import NAMES, dispatch
    from .capture import digest
    from .selection import fit, key, measure, pick, rows_for, transcript
else:
    from adaptive import NAMES, dispatch
    from capture import digest
    from selection import fit, key, measure, pick, rows_for, transcript


COSTS = {"ar": 9.0, "ctc": 4.0, "medium": 4.0, "small": 1.0}
CUTS = (
    0.0,
    0.00001,
    0.00002,
    0.00005,
    0.0001,
    0.0002,
    0.0005,
    0.001,
    0.002,
    0.005,
    0.01,
    0.02,
    0.05,
    0.1,
    0.2,
    0.5,
    1.0,
)


def emit(row, answer, cutoff):
    read = dict(zip(NAMES, row, strict=True))
    selected, stage, seen = dispatch(read.__getitem__, dict(cutoff=cutoff))
    return (read[selected]["text"] if selected else answer), stage, seen


def fit_threshold(rows, predictions, labels, ids):
    candidates = []
    for i in ids:
        row = rows[i]
        first, second = row[1], row[3]
        text = transcript(first)
        if not text.strip() or text != transcript(second):
            continue
        residual = math.sqrt(
            math.prod(max(1e-8, 1 - item["confidence"]) for item in (first, second))
        )
        gold = labels[i]["text"]
        baseline = predictions[i]
        fallback, _, seen = emit(row, baseline, 0)
        damage = any(
            fn(text) != fn(gold) and fn(gold) in (fn(baseline), fn(fallback)) for fn in (str, key)
        )
        candidates.append(
            (residual, labels[i]["source_sha256"], damage, sum(COSTS[k] for k in seen) - 5)
        )
    options = []
    for cutoff in CUTS:
        photos = {src for u, src, _, _ in candidates if u <= cutoff}
        if cutoff and (
            len(photos) < 25 or any(u <= cutoff * 2 and loss for u, _, loss, _ in candidates)
        ):
            continue
        gain = sum(g for u, _, _, g in candidates if u <= cutoff)
        options.append((-gain, cutoff))
    return min(options)[1]


def calibrate(folder, source, voter):
    weights = json.loads(voter.read_bytes())
    if tuple(weights["experts"]) != NAMES:
        raise ValueError("Expected the four-reader policy")
    labels = [json.loads(x) for x in source.read_text().splitlines()]
    rows = rows_for(folder, NAMES)
    if any(
        row[0]["sha256"] != label["image_sha256"] for row, label in zip(rows, labels, strict=True)
    ):
        raise ValueError("Unaligned development data")
    gold = [label["text"] for label in labels]
    if not np.allclose(fit(rows, gold), weights["weights"], rtol=0, atol=1e-8):
        raise ValueError("Voter training sample mismatch")
    folds = [
        int(hashlib.sha256(label["source_sha256"].encode()).hexdigest()[:8], 16) % 5
        for label in labels
    ]
    if len(set(folds)) != 5:
        raise ValueError("Missing source group")
    predictions = {}
    for i in range(5):
        for j in range(i, 5):
            train = [k for k, v in enumerate(folds) if v not in (i, j)]
            w = fit([rows[k] for k in train], [gold[k] for k in train])
            for k, v in enumerate(folds):
                if v in (i, j):
                    idx = pick(rows[k], w)
                    predictions[k, j if v == i else i] = (
                        rows[k][idx]["text"] if idx is not None else ""
                    )
    baseline = [predictions[k, f] for k, f in enumerate(folds)]
    answers = [""] * len(rows)
    calls = Counter()
    cutoffs = []
    for outer in range(5):
        inner = [k for k, v in enumerate(folds) if v != outer]
        cutoff = fit_threshold(rows, {k: predictions[k, outer] for k in inner}, labels, inner)
        cutoffs.append(cutoff)
        for k, v in enumerate(folds):
            if v == outer:
                answers[k], _, seen = emit(rows[k], baseline[k], cutoff)
                calls.update(seen.keys())
    threshold = fit_threshold(rows, baseline, labels, range(len(rows)))
    policy = dict(
        pair=["ctc", "small"],
        cutoff=threshold,
        confirm=True,
        full_voter_sha256=digest(voter),
        cost_priors=COSTS,
        calibration_margin=2.0,
    )
    return policy, dict(
        full=measure(baseline, gold), early=measure(answers, gold), calls=calls, cutoffs=cutoffs
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("cache", "dev", "voter", "output"):
        p.add_argument(name, type=Path)
    opt = p.parse_args()
    policy, report = calibrate(opt.cache, opt.dev, opt.voter)
    with opt.output.open("x") as f:
        json.dump(policy, f, indent=2)
    print(json.dumps(report, indent=2))
