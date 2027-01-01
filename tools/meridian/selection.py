"""Pick one visually supported transcript using a small, frozen decision model."""

import argparse
import hashlib
import json
import math
from pathlib import Path

import numpy as np
from rapidfuzz.distance import Levenshtein


def key(s):
    return " ".join(s.split()).casefold()


def agreement(a, b):
    return float(Levenshtein.normalized_similarity(key(a), key(b))) if a and b else 0.0


def features(reads):
    """No input strings, image fingerprints or paths become learned parameters."""
    result = []
    for i, r in enumerate(reads):
        t = r["text"].strip()
        n = key(t)
        conf = min(1.0, max(0.0, float(r["confidence"])))
        floor = min(1.0, max(0.0, float(r.get("floor", conf))))
        similarities = [agreement(t, x["text"]) for j, x in enumerate(reads) if j != i]
        close = [float(value == 1.0) for value in similarities]
        char_types = [
            float(any(fn(c) for c in t)) for fn in (str.isalpha, str.isdigit, str.isspace)
        ]
        common = [
            1.0,
            float(bool(t)),
            conf,
            floor,
            min(1.0, len(t) / 12),
            float(t.isascii()),
            *char_types,
            float(any(not (c.isalnum() or c.isspace()) for c in t)),
            min(1.0, -math.log(max(0.0001, 1 - conf)) / 8),
            sum(close) / max(1, len(close)),
            sum(similarities) / max(1, len(similarities)),
            max(similarities, default=0.0),
            float(len(n) == 1),
        ]
        per_expert = []
        for j, x in enumerate(reads):
            per_expert += [
                float(i == j),
                float(i == j) * conf,
                float(i == j) * floor,
                float(bool(n) and n == key(x["text"])),
                agreement(t, x["text"]),
            ]
        result.append(common + per_expert)
    return np.array(result)


def utility(text, gold):
    return 0.8 * float(key(text) == key(gold)) + 0.2 * agreement(text, gold)


def fit(rows, gold):
    x = []
    y = []
    for reads, label in zip(rows, gold, strict=True):
        xs = features(reads)
        for j, r in enumerate(reads):
            if r["text"].strip():
                x.append(xs[j])
                y.append(utility(r["text"], label))
    x = np.asarray(x)
    if not len(x):
        raise ValueError("no nonempty readings")
    return np.linalg.solve(x.T @ x + np.eye(x.shape[1]) * 2.0, x.T @ np.asarray(y))


def pick(reads, weights):
    values = features(reads) @ weights
    candidates = [i for i, r in enumerate(reads) if r["text"].strip()]
    if not candidates:
        return None
    return max(candidates, key=lambda i: values[i])


def measure(reads, gold):
    count = len(gold)

    def cer(t, g):
        return Levenshtein.distance(key(t), key(g))

    pairs = list(zip(reads, gold, strict=True))
    return dict(
        n=count,
        exact=sum(t == g for t, g in pairs),
        casefold_exact=sum(key(t) == key(g) for t, g in pairs),
        empty=sum(not t.strip() for t in reads),
        char_errors=sum(cer(t, g) for t, g in pairs),
        characters=sum(len(key(g)) for g in gold),
    )


def rows_for(folder, experts):
    data = []
    for name in experts:
        with (folder / (name + ".jsonl")).open() as f:
            data.append([json.loads(x) for x in f])
    rows = list(zip(*data, strict=True))
    for row in rows:
        if len({item["sha256"] for item in row}) != 1:
            raise ValueError("different crops supplied to voting models")
    return rows


def dev_report(rows, gold, experts, selected):
    report = {name: measure([r[j]["text"] for r in rows], gold) for j, name in enumerate(experts)}
    report["chosen"] = measure(selected, gold)
    report["at_least_one_exact"] = sum(
        any(key(x["text"]) == key(g) for x in row) for row, g in zip(rows, gold, strict=True)
    )
    return report


def train(rows, labels, experts):
    if not all(
        row[0]["sha256"] == label["image_sha256"] for row, label in zip(rows, labels, strict=True)
    ):
        raise ValueError("misaligned development predictions")
    gold = [r["text"] for r in labels]
    folds = [
        int(hashlib.sha256(str(r.get("source_sha256", r["image"])).encode()).hexdigest()[:8], 16)
        % 5
        for r in labels
    ]
    selected = [""] * len(labels)
    for i in range(5):
        training = [j for j, f in enumerate(folds) if f != i]
        weights = fit([rows[j] for j in training], [gold[j] for j in training])
        for j, f in enumerate(folds):
            if f == i:
                chosen = pick(rows[j], weights)
                selected[j] = rows[j][chosen]["text"] if chosen is not None else ""
    return dict(experts=experts, weights=fit(rows, gold).tolist(), folds=5), dev_report(
        rows, gold, experts, selected
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=("train", "validate", "predict"))
    p.add_argument("folder", type=Path)
    p.add_argument("policy", type=Path)
    p.add_argument("source", type=Path)
    p.add_argument("--experts", nargs="+")
    p.add_argument("--out", type=Path)
    opt = p.parse_args()
    if opt.action == "train":
        if not opt.experts:
            p.error("name the component readers")
        rows = rows_for(opt.folder, opt.experts)
        labels = [json.loads(s) for s in opt.source.read_text().splitlines()]
        policy, report = train(rows, labels, opt.experts)
        with opt.policy.open("x") as f:
            json.dump(policy, f, indent=2)
        print(json.dumps(report, indent=2))
        return
    policy = json.loads(opt.policy.read_text())
    rows = rows_for(opt.folder, policy["experts"])
    choices = [pick(r, policy["weights"]) for r in rows]
    selected = [r[k]["text"] if k is not None else "" for r, k in zip(rows, choices, strict=True)]
    if opt.action == "validate":
        labels = [json.loads(x) for x in opt.source.read_text().splitlines()]
        if not all(
            row[0]["sha256"] == label["image_sha256"]
            for row, label in zip(rows, labels, strict=True)
        ):
            raise ValueError("misaligned validation predictions")
        gold = [label["text"] for label in labels]
        print(json.dumps(dev_report(rows, gold, policy["experts"], selected), indent=2))
        return
    if not opt.out:
        p.error("specify an output file")
    index = json.loads((opt.source / "index.json").read_text())
    if len(index) != len(rows):
        raise ValueError("incomplete run")
    with opt.out.open("x") as f:
        for entry, prediction, observations, k in zip(index, selected, rows, choices, strict=True):
            if entry["image_sha256"] != observations[0]["sha256"]:
                raise ValueError("crop digest mismatch")
            result = dict(
                entry,
                prediction=prediction,
                words=[],
                status="read" if prediction else "empty",
                selected=policy["experts"][k] if k is not None else None,
            )
            f.write(json.dumps(result) + "\n")


if __name__ == "__main__":
    main()
