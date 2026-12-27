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
import argparse, collections, json, sys, tempfile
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

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("pred"); ap.add_argument("--half", default="dev"); ap.add_argument("--per-doc", action="store_true")
    a = ap.parse_args()
    if a.half != "dev" and a.per_doc: sys.exit("the held-out half is read as an aggregate only")
    halves = json.load(open(HERE / "split.json")); total = collections.Counter(); floor = []; f1s = []; bytype = collections.defaultdict(list); ms = []; uns = 0; cells_by_type = collections.defaultdict(collections.Counter)
    for row in sp.load():
        if halves.get(row["id"], [None, None])[1] != a.half: continue
        f = Path(a.pred) / f"{name(row['id'])}.json"
        if not f.exists(): continue
        p = json.load(open(f)); s = json.loads(row["data_schema"])
        f1, c, _ = score(row, p["data"]); total += c; cells_by_type[halves[row['id']][0]] += c; f1s.append(f1); bytype[halves[row["id"]][0]].append(f1)
        floor.append(score(row, blank(s, s))[0]); ms.append(p.get("ms", 0)); uns += p.get("missing_source", 0)
        if a.per_doc: print(f"{f1:.3f} floor {floor[-1]:.3f} {halves[row['id']][0]} {row['id']} {dict(c)}")
    n = len(f1s)
    if not n: sys.exit("no predictions")
    ms.sort()
    r = rates(total); by = lambda v: sum(v) / len(v)
    exact_by_type = [100 * c["exact"] / max(1, c["exact"] + c["wrong"] + c["abstained"]) for c in cells_by_type.values()]
    print(f"{a.half}: {n} documents, {len(bytype)} types, {r['filled']} fields with a value")
    print(f"  of the fields with a value: exact {r['exact']}%  wrong {r['wrong']}%  abstained {r['abstained']}%   (mean over types: exact {by(exact_by_type):.1f}%)")
    print(f"  of the values we gave:      right {r['precision']}%  filled in where nothing belongs {r['invented_per_given']}%  not in the document {uns}")
    print(f"  official value F1 {by(f1s):.3f}  (all null scores {by(floor):.3f});  mean over types {by([by(v) for v in bytype.values()]):.3f}")
    print(f"  time to fill the schema: median {ms[n // 2]:.1f} ms, 95th percentile {ms[int(n * .95)]:.1f} ms per document;  cells {dict(total)}")
