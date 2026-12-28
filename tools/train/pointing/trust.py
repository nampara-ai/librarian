#!/usr/bin/env python3
"""Fit how far a given value can be believed, for single values and for table cells, on synthetic documents.
usage: trust.py CLAIMS_DIR TRUTH_DIR OUT.json [--pull X] [--without NAME,...]
The signals are those the `pointing` example records with `claims`. Logistic regression; the figures printed are for
documents that a fit did not see (five folds). No evaluation document is read here."""
import argparse, json, re
from pathlib import Path
import numpy as np
NAMES = {"single": "one odds margin rivals scan likeness colon fit digits inside right below long doubt crowded full".split(), "cell": "one strength share scan headed digits long spans rows follows doubt full".split()}

def plain(v): return re.sub(r"\W", "", str(v)).lower() if not isinstance(v, (int, float)) or isinstance(v, bool) else str(round(float(v), 4)).removesuffix(".0")
def same(a, b): return a is not None and b is not None and plain(a) == plain(b)

def aligned(ours, true):
    """The true record for each record of ours, in order, with as many equal values as possible."""
    n, m = len(ours), len(true); hit = lambda a, b: sum(same(v, b.get(k)) for k, v in a.items()) if isinstance(a, dict) else int(same(a, b))
    s = np.zeros((n + 1, m + 1)); g = [[hit(a, b) for b in true] for a in ours]
    for i in range(n - 1, -1, -1):
        for j in range(m - 1, -1, -1): s[i][j] = max(s[i + 1][j], s[i][j + 1], s[i + 1][j + 1] + g[i][j] + 1e-3)
    out, i, j = {}, 0, 0
    while i < n and j < m:
        if s[i][j] == s[i + 1][j + 1] + g[i][j] + 1e-3: out[i] = j; i += 1; j += 1
        elif s[i][j] == s[i + 1][j]: i += 1
        else: j += 1
    return out

def fullness(fields):
    """For every value of a list of records, how full its record is against the fullest one of the list. The program does the same."""
    of = lambda p: m.group(1) if (m := re.match(r"(.*/\d+)/", p)) else None; count, most = {}, {}
    for x in fields:
        if x["status"] == "found" and (k := of(x["path"])): count[k] = count.get(k, 0) + 1
    for k, n in count.items(): most[k.rsplit("/", 1)[0]] = max(n, most.get(k.rsplit("/", 1)[0], 0))
    return lambda p: count[k] / most[k.rsplit("/", 1)[0]] if (k := of(p)) in count else 1.

def rows(claims, truth):
    """kind, document, signals and whether the value is right, for every value given."""
    out = []
    for f in sorted(Path(claims).glob("*.json")):
        t, d = json.load(open(Path(truth) / f"{f.stem}.truth.json")), json.load(open(f)); maps = {k: aligned(v, t.get(k) or []) for k, v in d["data"].items() if isinstance(v, list)}
        full = fullness(d["fields"])
        for x in d["fields"]:
            if x["status"] != "found" or not x.get("signals"): continue
            kind = "cell" if x["place"] == "cell" else "single"
            if len(x["signals"]) < len(NAMES[kind]): x["signals"].append(full(x["path"]))
            path = x["path"].split("/")[1:]; ours, true = d["data"], t
            if len(path) > 1:
                k, i = path[0], int(path[1]); j = maps[k].get(i); ours = ours[k][i]; true = t[k][j] if j is not None else {}; path = path[2:]
                if not path: ours, true, path = {"": ours}, {"": true or None}, [""]
            out.append((kind, f.stem, x["signals"], same(ours.get(path[0]), true.get(path[0]) if isinstance(true, dict) else None), x["confidence"]))
    return out

def fit(X, y, w, pull):
    b = np.zeros(X.shape[1])
    for _ in range(80):
        p = 1 / (1 + np.exp(-np.clip(X @ b, -30, 30))); g = X.T @ (w * (p - y)) + pull * b * (np.arange(len(b)) > 0)
        step = np.linalg.solve((X * (w * p * (1 - p))[:, None]).T @ X + pull * np.eye(len(b)) * (np.arange(len(b)) > 0) + 1e-6 * np.eye(len(b)), g); b -= step
        if np.abs(step).max() < 1e-7: break
    return b

def table(p, y, by=None):
    for lo, hi in ((0, .5), (.5, .6), (.6, .7), (.7, .8), (.8, .9), (.9, 1.01)):
        g = (p >= lo) & (p < hi)
        if g.any(): print(f"   {lo:.1f}-{min(hi, 1):.1f}  n {g.sum():5}  right {100 * y[g].mean():5.1f}%" + (f"   mean over types {100 * np.mean([y[g & (by == t)].mean() for t in set(by[g])]):5.1f}% ({len(set(by[g]))} types)" if by is not None else ""))

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("claims"); ap.add_argument("truth"); ap.add_argument("out"); ap.add_argument("--pull", type=float, default=1.); ap.add_argument("--without", default=""); a = ap.parse_args()
    R, out = rows(a.claims, a.truth), {}
    for kind in ("single", "cell"):
        own = [r for r in R if r[0] == kind]; X = np.array([r[2] for r in own], float); y = np.array([r[3] for r in own], float); docs = np.array([r[1] for r in own]); X[:, [NAMES[kind].index(n) for n in a.without.split(",") if n in NAMES[kind]]] = 0
        names, back, count = np.unique(docs, return_inverse=True, return_counts=True); w = 1 / np.sqrt(count[back]); fold = back % 5; p = np.zeros(len(y))
        for k in range(5): p[fold == k] = 1 / (1 + np.exp(-X[fold == k] @ fit(X[fold != k], y[fold != k], w[fold != k], a.pull)))
        b = fit(X, y, w, a.pull); print(kind, len(y), "values,", f"{100 * y.mean():.1f}% right"); print("  before"); table(np.array([r[4] for r in own]), y); print("  fitted"); table(p, y); out[kind] = [round(float(v), 3) for v in b]; print("  ", {n: round(float(v), 2) for n, v in zip(NAMES[kind], b)})
    json.dump(out, open(a.out, "w"))
