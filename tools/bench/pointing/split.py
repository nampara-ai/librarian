"""Development and held-out halves of ExtractBench by document TYPE. Two documents are of one type when the leaf paths of
their schemas agree by at least half (Jaccard). The half of a type follows from a hash of its most common leaf paths."""
import json, hashlib, collections, sys
from pathlib import Path
D = Path(__file__).parent / "data/eb"

def deref(s, root):
    while isinstance(s, dict) and "$ref" in s:
        t = root
        for p in s["$ref"].lstrip("#/").split("/"): t = t[p]
        s = {**t, **{k: v for k, v in s.items() if k != "$ref"}}
    return s

def leaves(s, root, path="", depth=0):
    s = deref(s, root)
    if depth > 12 or not isinstance(s, dict): return
    for k in ("anyOf", "oneOf", "allOf"):
        if k in s:
            for a in s[k]: yield from leaves(a, root, path, depth + 1)
            return
    if "properties" in s:
        for k, v in s["properties"].items(): yield from leaves(v, root, f"{path}.{k}", depth + 1)
    elif "items" in s: yield from leaves(s["items"], root, path + "[]", depth + 1)
    elif s.get("type") != "null": yield path

def load():
    rows = []
    for part in ("short", "medium", "long"):
        f = D / f"{part}.jsonl"
        if f.exists(): rows += [json.loads(l) for l in open(f)]
    return rows

def types(rows):
    sets = [frozenset(leaves(json.loads(r["data_schema"]), json.loads(r["data_schema"]))) for r in rows]
    uniq = [s for s, _ in collections.Counter(sets).most_common()]
    root = {}
    for i, s in enumerate(uniq):
        for t in uniq[:i]:
            if len(s & t) * 2 >= len(s | t): root[s] = root[t]; break
        else: root[s] = s
    out = {}
    for r, s in zip(rows, sets):
        key = "\n".join(sorted(root[s]))
        h = hashlib.sha256(key.encode()).hexdigest()
        out[r["id"]] = (h[:8], "dev" if int(h, 16) % 2 else "hold")
    return out

if __name__ == "__main__":
    rows = load(); t = types(rows)
    by = collections.defaultdict(list)
    for r in rows: by[t[r["id"]]].append(r["id"])
    print(len(rows), "documents", len(by), "types")
    for half in ("dev", "hold"):
        g = {k: v for k, v in by.items() if k[1] == half}
        print(half, len(g), "types", sum(map(len, g.values())), "documents")
        if half == "dev":
            for k, v in sorted(g.items(), key=lambda x: -len(x[1])): print("  ", k[0], len(v), sorted(v)[0], len(set(leaves(json.loads(next(r for r in rows if r['id']==v[0])['data_schema']), json.loads(next(r for r in rows if r['id']==v[0])['data_schema'])))))
