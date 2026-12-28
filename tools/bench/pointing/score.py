#!/usr/bin/env python3
"""Score extractions against ExtractBench with the published scorer and with our own accounting.

usage: score.py PRED_DIR [--half dev|hold] [--per-doc]
PRED_DIR holds <split>__<stem>.json: {"data": {...}, "ms": float, "missing_source": int}
Every cell the official scorer counts falls in one class:
  exact      truth has a value, ours is accepted
  wrong      truth has a value, ours is another one
  abstained  truth has a value, ours is null or missing
  invented   truth is null or has no such cell, ours is a value  ("filled in" where nothing belongs)
  blank      ours is null and that is accepted
unsourced counts values that the document does not contain; it must be 0 by construction."""
import argparse, collections, json, re, sys, tempfile
from datetime import UTC, datetime
from pathlib import Path
HERE = Path(__file__).parent
sys.path[:0] = [str(HERE), str(HERE / "scorer")]
import split as sp
from extract_bench.evaluation.evaluators.extract import ExtractEvaluator
from extract_bench.evaluation.score_case import load_extract_test_case
from extract_bench.schemas.extract_output import ExtractOutput
from extract_bench.schemas.pipeline_io import InferenceRequest, InferenceResult
from extract_bench.schemas.product import ProductType
from extract_bench.test_cases.extract_field_paths import get_path, parse_field_path

MISSING = object()

def name(i): return i.replace("/", "__")

def value(tree, path):
    """The value at a path of the scorer; MISSING when the scorer rearranged its input and the path is not in ours."""
    return None if path is None else get_path(tree, parse_field_path(path), MISSING)

def score(row, data):
    with tempfile.TemporaryDirectory() as d:
        t = Path(d) / "x.test.json"
        t.write_text(json.dumps({"data_schema": json.loads(row["data_schema"]),
                                 "expected_output": json.loads(row["expected_output"]),
                                 "_field_rules": json.loads(row["field_rules"])}))
        pdf = Path(d) / "x.pdf"; pdf.write_bytes(b"")
        case = load_extract_test_case(t, source_file=pdf)
    now = datetime.now(UTC)
    res = InferenceResult(request=InferenceRequest(example_id=case.test_id, source_file_path="x.pdf", product_type=ProductType.EXTRACT),
        pipeline_name="librarian", product_type=ProductType.EXTRACT, raw_output={},
        output=ExtractOutput(example_id=case.test_id, pipeline_name="librarian", extracted_data=data, field_citations=[]),
        started_at=now, completed_at=now, latency_in_ms=0)
    cells = []
    bundle = ExtractEvaluator().compute_metrics(res, case, value_cells=cells)
    f1 = next(m.value for m in bundle.metrics if m.metric_name == "extract_unified_value_f1")
    truth = json.loads(row["expected_output"])
    c = collections.Counter(); detail = []
    for cell in cells:
        g, p = value(truth, cell.gt_path), value(data, cell.pred_path)
        empty = lambda v: v is None or v == "" or v == []
        if g is MISSING or p is MISSING:
            c["unlocated"] += 1; continue
        # Nothing given is never exact, even where the scorer accepts null as a second reading.
        k = ("blank" if empty(p) else "exact") if cell.value_correct else \
            "blank" if empty(g) and empty(p) else "invented" if empty(g) else "abstained" if empty(p) else "wrong"
        c[k] += 1; detail.append((k, cell.gt_path, cell.pred_path, g, p))
    return f1, c, detail

def rates(c):
    filled = c["exact"] + c["wrong"] + c["abstained"]; given = c["exact"] + c["wrong"] + c["invented"]
    r = lambda a, b: round(100 * a / b, 1) if b else None
    return dict(filled=filled, exact=r(c["exact"], filled), wrong=r(c["wrong"], filled), abstained=r(c["abstained"], filled),
                invented_per_given=r(c["invented"], given), precision=r(c["exact"], given))

def blank(schema, root, depth=0):
    s = sp.deref(schema, root)
    for k in ("anyOf", "oneOf"):
        if k in s:
            opts = [sp.deref(a, root) for a in s[k]]
            full = [a for a in opts if a.get("type") != "null"]
            return blank(full[0], root, depth + 1) if full and ("properties" in full[0]) else ([] if full and "items" in full[0] else None)
    if "properties" in s and depth < 12: return {k: blank(v, root, depth + 1) for k, v in s["properties"].items()}
    if s.get("type") == "array" or "items" in s: return []
    return None

def plain(v):
    """A loose form in which a printed value and a true value can be compared."""
    if isinstance(v, bool) or v is None: return ("b", str(v))
    s = str(v).strip(); n = re.sub(r"[\s$€£,%]", "", s); n = "-" + n[1:-1] if re.fullmatch(r"\(.+\)", n) else n
    try: return ("n", round(float(n), 4))
    except ValueError: pass
    d = re.fullmatch(r"(\d{4})-(\d\d?)-(\d\d?)", s) or re.fullmatch(r"(\d\d?)[/.-](\d\d?)[/.-](\d{2,4})", s)
    if d: return ("d", tuple(sorted(int(x) % 100 for x in d.groups())))
    return ("s", re.sub(r"\W", "", s).lower())

def pointer(path): return "/" + re.sub(r"\[(\d+)\]", r"/\1", path).replace(".", "/")

def causes(detail, fields):
    """Why a true value was not given: never a candidate, or a candidate that was not chosen."""
    by = {f["path"]: f for f in fields}; c = collections.Counter()
    for kind, gp, pp, g, p in detail:
        if kind not in ("abstained", "wrong"): continue
        f = by.get(pointer(pp or gp)); inlist = "[" in (gp or pp)
        said = [] if f is None else [o[0] for o in f.get("offers", [])] + ([f["printed"]] if f.get("printed") else [])
        c[(kind, "candidate, not chosen" if plain(g) in map(plain, said) else "never a candidate", "in a list" if inlist else "single")] += 1
    return c

mean = lambda v: sum(v) / len(v) if v else 0.
share = lambda a, b: 100 * a / b if b else None

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("pred"); ap.add_argument("--half", default="dev"); ap.add_argument("--per-doc", action="store_true")
    ap.add_argument("--per-type", action="store_true"); ap.add_argument("--curve", action="store_true", help="PRED_DIR must come from a run that withholds nothing")
    a = ap.parse_args()
    if a.half != "dev" and (a.per_doc or a.per_type): sys.exit("the held-out half is read as an aggregate only")
    halves = json.load(open(HERE / "split.json")); kinds = collections.defaultdict(collections.Counter); why = collections.Counter(); reasons = collections.defaultdict(collections.Counter)
    f1s = collections.defaultdict(list); floor = collections.defaultdict(list); ms = []; uns = 0; claims = collections.defaultdict(list)
    for row in sp.load():
        if halves.get(row["id"], [None, None])[1] != a.half: continue
        f = Path(a.pred) / f"{name(row['id'])}.json"
        if not f.exists(): continue
        p = json.load(open(f)); s = json.loads(row["data_schema"]); t = halves[row["id"]][0]
        f1, c, detail = score(row, p["data"]); kinds[t] += c; f1s[t].append(f1); floor[t].append(score(row, blank(s, s))[0])
        ms.append(p.get("ms", 0)); uns += p.get("missing_source", 0); own = causes(detail, p["fields"]); why += own; reasons[t] += own
        if a.curve:
            by = {x["path"]: x["confidence"] for x in p["fields"]}
            claims[t] += [(k, by.get(pointer(pp), 0.) if pp else 0.) for k, _, pp, _, _ in detail]
        if a.per_doc: print(f"{f1:.3f} floor {floor[t][-1]:.3f} {t} {row['id']} {dict(c)}")
    if not ms: sys.exit("no predictions")
    ms.sort(); n = len(ms); total = sum(kinds.values(), collections.Counter())
    full = lambda c: c["exact"] + c["wrong"] + c["abstained"]; given = lambda c: c["exact"] + c["wrong"] + c["invented"]
    def line(label, k): print(f"  {label:34} by type {mean([share(c[k], full(c)) for c in kinds.values() if full(c)]):5.1f}%   pooled {share(total[k], full(total)):5.1f}%")
    print(f"{a.half}: {n} documents, {len(kinds)} types, {full(total)} fields with a value")
    line("exact", "exact"); line("wrong", "wrong"); line("abstained", "abstained")
    sure = [share(c["exact"], given(c)) for c in kinds.values() if given(c)]
    print(f"  {'right, of the values given':34} by type {mean(sure):5.1f}%   pooled {share(total['exact'], given(total)):5.1f}%")
    inv = [share(c["invented"], given(c)) for c in kinds.values() if given(c)]
    print(f"  {'filled in where nothing belongs':34} by type {mean(inv):5.1f}%   pooled {share(total['invented'], given(total)):5.1f}%   (of the values given);  not in the document {uns}")
    print(f"  official value F1 by type {mean([mean(v) for v in f1s.values()]):.3f} (all null {mean([mean(v) for v in floor.values()]):.3f}), by document {mean(sum(f1s.values(), [])):.3f} (all null {mean(sum(floor.values(), [])):.3f})")
    print(f"  time to fill the schema: median {ms[n // 2]:.1f} ms, 95th percentile {ms[int(n * .95)]:.1f} ms per document;  cells {dict(total)}")
    if a.half == "dev":
        print("  true values not given, by cause:", "; ".join(f"{k[0]}, {k[1]}, {k[2]} {v}" for k, v in sorted(why.items())))
    if a.per_type:
        for t, c in sorted(kinds.items(), key=lambda x: -mean(f1s[x[0]])):
            r = lambda k: f"{share(c[k], full(c)) or 0:5.1f}"
            print(f"    {t[:12]:12} n={len(f1s[t]):2} fields {full(c):6} exact {r('exact')} wrong {r('wrong')} abstained {r('abstained')} invented {c['invented']:4}  F1 {mean(f1s[t]):.3f} (all null {mean(floor[t]):.3f})")
        print("  share of the true values not given or given wrong, by cause (never: the value was no candidate; passed: it was one and another or none was chosen)")
        names = sorted({k for c in reasons.values() for k in c}); print("    " + " " * 13 + "".join(f"{' '.join(k)[:24]:>26}" for k in names))
        for t, c in sorted(reasons.items(), key=lambda x: -mean(f1s[x[0]])):
            print(f"    {t[:12]:12} " + "".join(f"{share(c[k], full(kinds[t])) or 0:25.1f}%" for k in names))
        print(f"    {'mean':12} " + "".join(f"{mean([share(c[k], full(kinds[t])) or 0 for t, c in reasons.items()]):25.1f}%" for k in names))
    if a.curve:
        print("  withheld below   exact  wrong  abstained   right of given   (means over types)")
        for cut in (0, .1, .2, .3, .4, .5, .6, .7, .8, .9, .95, .98):
            rows = []
            for t, v in claims.items():
                k = collections.Counter(x if x in ("abstained", "blank") or conf >= cut else ("blank" if x == "invented" else "abstained") for x, conf in v)
                rows.append((share(k["exact"], full(k)), share(k["wrong"], full(k)), share(k["abstained"], full(k)), share(k["exact"], given(k))))
            m = [mean([r[i] for r in rows if r[i] is not None]) for i in range(4)]
            print(f"    {cut:4}         {m[0]:6.1f} {m[1]:6.1f} {m[2]:9.1f} {m[3]:13.1f}")
