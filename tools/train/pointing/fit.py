#!/usr/bin/env python3
"""Fit the weights of the pointing chooser on synthetic documents.
usage: fit.py CLAIMS_DIR TRUTH_DIR OUT.json [--start WEIGHTS]
CLAIMS_DIR: output of the `pointing` example with `claims`; TRUTH_DIR: NAME.truth.json of synth.py. A claim is right when
its value is the true one. Logistic regression with a small pull towards zero; one document in five is kept aside and
the scores are given for those. No evaluation document is read here."""
import argparse, json, re
from pathlib import Path
import numpy as np
ap = argparse.ArgumentParser(); ap.add_argument("claims"); ap.add_argument("truth"); ap.add_argument("out"); ap.add_argument("--pull", type=float, default=1.)
a = ap.parse_args(); X, y, w, doc, names = [], [], [], [], None
plain = lambda v: re.sub(r"\W", "", str(v)).lower() if not isinstance(v, (int, float)) else round(float(v), 4)
for d, f in enumerate(sorted(Path(a.claims).glob("*.json"))):
    truth = json.load(open(Path(a.truth) / f"{f.stem}.truth.json")); by = {}
    for c in json.load(open(f))["claims"]: by.setdefault(c["path"], []).append(c)
    for path, cs in by.items():
        if path.count("/") != 1: continue
        t = truth.get(path[1:])
        for c in cs:
            X.append(c["features"]); y.append(t is not None and c["value"] is not None and plain(c["value"]) == plain(t)); w.append(1 / len(cs)); doc.append(d)
X, y, w, doc = np.array(X, float), np.array(y, float), np.array(w), np.array(doc); test = doc % 5 == 4; train = ~test
b = np.zeros(X.shape[1])
for _ in range(60):
    p = 1 / (1 + np.exp(-X[train] @ b)); g = X[train].T @ (w[train] * (p - y[train])) + a.pull * b * (np.arange(len(b)) > 0)
    H = (X[train] * (w[train] * p * (1 - p))[:, None]).T @ X[train] + a.pull * np.eye(len(b)); step = np.linalg.solve(H, g); b -= step
    if np.abs(step).max() < 1e-7: break
p = 1 / (1 + np.exp(-X[test] @ b))
print(f"{len(set(doc))} documents, {len(X)} claims, {100 * y.mean():.1f}% right; kept aside {test.sum()}")
for cut in (.3, .5, .7, .9): g = p >= cut; print(f"  given at {cut}: right {100 * y[test][g].mean() if g.any() else 0:.1f}%  of the right claims {100 * y[test][g].sum() / max(1, y[test].sum()):.1f}%")
json.dump([round(float(x), 4) for x in b], open(a.out, "w")); print(np.round(b, 2).tolist())
