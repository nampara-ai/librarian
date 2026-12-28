"""Which printed caption belongs to a field? Ranks every run of words of a document as the caption of a field.
A run is right when the true value stands inline after it, right of it or below it. Development half only.
usage: captions.py LAYOUTS"""
import sys, json, re, unicodedata, collections, struct
from pathlib import Path
import numpy as np
HERE = Path(__file__).parent; sys.path[:0] = [str(HERE), str(HERE / "scorer")]
import split as sp
from score import plain

class Static:
    """Model2vec table: mean of the token vectors, unit length."""
    def __init__(s, d):
        raw = open(f"{d}/model.safetensors", "rb").read(); n = struct.unpack("<Q", raw[:8])[0]; h = json.loads(raw[8:8 + n]); (k, m), = [x for x in h.items() if x[0] != "__metadata__"]
        s.t = np.frombuffer(raw[8 + n:][slice(*m["data_offsets"])], {"F32": "<f4", "F16": "<f2"}[m["dtype"]]).reshape(m["shape"]).astype("f4")
        s.v = json.load(open(f"{d}/tokenizer.json"))["model"]["vocab"]; s.memo = {}
    def ids(s, text):
        text = "".join(c for c in unicodedata.normalize("NFD", text.lower()) if unicodedata.category(c) != "Mn"); out = []
        for w in re.findall(r"\w+|[^\w\s]", text.replace("_", " ")):
            i, got = 0, []
            while i < len(w):
                j = next((j for j in range(len(w), i, -1) if ("##" if i else "") + w[i:j] in s.v), None)
                if j is None: got = []; break
                got.append(s.v[("##" if i else "") + w[i:j]]); i = j
            out += got
        return out
    def __call__(s, text):
        if text not in s.memo:
            i = s.ids(text); v = s.t[i].mean(0) if i else np.zeros(s.t.shape[1], "f4"); s.memo[text] = v / (np.linalg.norm(v) + 1e-9)
        return s.memo[text]

def split_key(k): return re.sub(r"([a-z])([A-Z])", r"\1 \2", k).replace("_", " ").lower()
LIGHT = set("the of a an and or to for in on is at by de la le der die das und von du des et".split())
def toks(s): return [t for t in re.findall(r"[^\W_]+", s.lower())]
def tokenlike(a, b):
    if a == b: return 1.
    if min(len(a), len(b)) >= 3 and (a.startswith(b) or b.startswith(a)): return .8
    return 0.
def lexical(key, seg):
    w = lambda t: .12 if t in LIGHT else 1.
    k, g = toks(key), toks(seg)
    if not k or not g: return 0.
    cover = sum(w(a) * max(tokenlike(a, b) for b in g) for a in k) / sum(map(w, k)); clean = sum(w(b) * max(tokenlike(a, b) for a in k) for b in g) / sum(map(w, g))
    return cover ** .6 * clean ** .4

def leaves(schema, truth, root, path=""):
    s = sp.deref(schema, root)
    for k in ("anyOf", "oneOf"):
        if k in s: s = next((x for x in (sp.deref(a, root) for a in s[k]) if x.get("type") != "null"), s) | {q: s[q] for q in ("description", "title") if q in s}
    if "properties" in s:
        for k, v in s["properties"].items():
            if isinstance(truth, dict): yield from leaves(v, truth.get(k), root, f"{path}/{k}")
    elif s.get("type") != "array" and truth not in (None, "", []) and not isinstance(truth, bool): yield path, s.get("description") or schema.get("description") or "", truth

def runs(page):
    ws = [w for w in page["words"] if not w.get("excluded") and not w.get("rotated") and w["text"].strip()]
    ws.sort(key=lambda w: w["bbox"]["y"] + w["bbox"]["h"] / 2); lines = []
    for w in ws:
        c = w["bbox"]["y"] + w["bbox"]["h"] / 2
        if lines and abs(lines[-1][0] - c) <= .4 * max(w["size"], w["bbox"]["h"], 4): lines[-1][1].append(w)
        else: lines.append((c, [w]))
    out = []
    for l, (_, line) in enumerate(lines):
        line.sort(key=lambda w: w["bbox"]["x"]); last = None
        for w in line:
            b = w["bbox"]
            if last is None or b["x"] - last > .95 * max(w["size"], 4): out.append([l, []])
            out[-1][1].append(w); last = b["x"] + b["w"]
    return out

def pairs(page):
    """(caption text, value text) for every place a caption can have its value."""
    r = runs(page); text = lambda ws: " ".join(w["text"] for w in ws); box = lambda ws: (min(w["bbox"]["x"] for w in ws), ws[0]["bbox"]["y"], max(w["bbox"]["x"] + w["bbox"]["w"] for w in ws))
    for i, (l, ws) in enumerate(r):
        for k in range(1, len(ws)): yield text(ws[:k]), text(ws[k:])
        if i + 1 < len(r) and r[i + 1][0] == l: yield text(ws), text(r[i + 1][1])
        a = box(ws)
        under = [x for x in r[i + 1:] if l < x[0] <= l + 3 and box(x[1])[0] < a[2] and box(x[1])[2] > a[0]]
        if under: yield text(ws), text(under[0][1])

if __name__ == "__main__":
    E = Static(HERE / "potion"); halves = json.load(open(HERE / "split.json")); res = collections.defaultdict(lambda: collections.defaultdict(list)); none = 0; seen = 0
    for r in sp.load():
        t, h = halves[r["id"]]; f = Path(sys.argv[1]) / (Path(r["pdf"]).stem + ".layout.json")
        if h != "dev" or not f.exists(): continue
        sch = json.loads(r["data_schema"]); L = json.load(open(f)); cand = collections.defaultdict(set)
        for p in L["pages"][:12]:
            for c, v in pairs(p): cand[c].add(v)
        caps = [c for c in cand if len(c) < 90 and re.search(r"[^\W\d_]", c)]
        if not caps: continue
        V = np.stack([E(c) for c in caps])
        for path, desc, truth in leaves(sch, json.loads(r["expected_output"]), sch):
            g = plain(truth); right = np.array([any(plain(v) == g or str(truth).lower() == v.lower()[:len(str(truth))] for v in cand[c]) for c in caps]); seen += 1
            if not right.any(): none += 1; continue
            key = split_key(path.split("/")[-1]); both = f"{key}. {desc[:200]}"
            lex = np.array([lexical(key, c) for c in caps]); ek = V @ E(key); ed = V @ E(both)
            lexd = np.array([max([lexical(q, c) for q in re.findall(r"['\"“‘]([^'\"”’]{2,60})['\"”’]", desc)] or [0]) for c in caps])
            ways = {"words of the key": lex, "words of key, quotes of description": np.maximum(lex, lexd), "embedding of key": ek, "embedding of key + description": ed,
                    "key words + key embedding": lex + .5 * ek, "all together": np.maximum(lex, lexd) + .4 * ek + .3 * ed}
            for n, s in ways.items():
                best = s[right].max(); rank = 1 + int((s > best + 1e-6).sum()); res[n][t].append(0 if best <= 0 else 1 / rank)
    print(f"{seen} single fields with a value; for {none} the value stands beside no run of words")
    print(f"{'':38} first   in 3   in 10   mean reciprocal rank  (means over {len(res['embedding of key'])} types)")
    for n, by in res.items():
        m = lambda f: 100 * np.mean([np.mean([f(x) for x in v]) for v in by.values()])
        print(f"{n:38} {m(lambda x: x >= 1):5.1f}  {m(lambda x: x >= 1/3 - 1e-6):5.1f}  {m(lambda x: x >= .1 - 1e-6):5.1f}   {m(lambda x: x) / 100:.3f}")
