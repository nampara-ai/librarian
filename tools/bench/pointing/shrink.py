"""How small can the static table get? Same ranking as captions.py, key words + key embedding, for smaller tables. Development half."""
import sys, json, re, collections
from pathlib import Path
import numpy as np
from captions import *
halves = json.load(open(HERE / "split.json")); base = Static(HERE / "potion"); T = base.t
def q8(t):
    s = np.abs(t).max(1, keepdims=True) / 127 + 1e-12; return np.round(t / s).astype("i1") * s
u, sv, vt = np.linalg.svd(T - 0, full_matrices=False)
tables = {"64 numbers, 4 bytes (7.6 MB)": T, "64, 1 byte (2.0 MB)": q8(T), "32, 1 byte (1.1 MB)": q8(T @ vt[:32].T), "16, 1 byte (0.6 MB)": q8(T @ vt[:16].T)}
docs = []
for r in sp.load():
    t, h = halves[r["id"]]; f = Path(sys.argv[1]) / (Path(r["pdf"]).stem + ".layout.json")
    if h != "dev" or not f.exists(): continue
    sch = json.loads(r["data_schema"]); L = json.load(open(f)); cand = collections.defaultdict(set)
    for p in L["pages"][:12]:
        for c, v in pairs(p): cand[c].add(v)
    caps = [c for c in cand if len(c) < 90 and re.search(r"[^\W\d_]", c)]; fs = []
    for path, desc, truth in leaves(sch, json.loads(r["expected_output"]), sch):
        g = plain(truth); right = np.array([any(plain(v) == g or str(truth).lower() == v.lower()[:len(str(truth))] for v in cand[c]) for c in caps])
        if len(caps) and right.any(): key = split_key(path.split("/")[-1]); fs.append((key, right, np.array([lexical(key, c) for c in caps])))
    if fs: docs.append((t, caps, fs))
def show(n, score):
    by = collections.defaultdict(list)
    for t, caps, fs in docs:
        ctx = score(caps)
        for key, right, lex in fs:
            s = ctx(key, lex); best = s[right].max(); by[t].append(0 if best <= 0 else 1 / (1 + int((s > best + 1e-6).sum())))
    m = lambda f: 100 * np.mean([np.mean([f(x) for x in v]) for v in by.values()])
    print(f"{n:42} first {m(lambda x: x >= 1):5.1f}  in 3 {m(lambda x: x >= 1/3 - 1e-6):5.1f}  in 10 {m(lambda x: x >= .1 - 1e-6):5.1f}")
show("words only", lambda caps: lambda k, l: l)
for n, tab in tables.items():
    E = Static.__new__(Static); E.t = tab.astype("f4"); E.v = base.v; E.memo = {}
    def score(caps, E=E):
        V = np.stack([E(c) for c in caps]); return lambda k, l: l + .5 * (V @ E(k))
    show(n, score)
# what a user of the ten best of each source would see: is a right caption among the first ten by words or the first n by embedding?
E = base
for n in (0, 3, 5, 10):
    by = collections.defaultdict(list)
    for t, caps, fs in docs:
        V = np.stack([E(c) for c in caps])
        for key, right, lex in fs:
            words = {i for i in np.argsort(-lex)[:10] if lex[i] >= .5}; near = set(np.argsort(-(V @ E(key)))[:n].tolist()); by[t].append(any(right[i] for i in words | near))
    print(f"right caption offered: words with likeness 0.5 and more, plus the {n:2} nearest by embedding: {100 * np.mean([np.mean(v) for v in by.values()]):.1f}%")
