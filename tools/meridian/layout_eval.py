"""Aggregate DP-Bench replay. Use the official scorer's dependencies on PYTHONPATH.

python tools/meridian/layout_eval.py BENCH STOCK_DIRECTORY OUTPUT_DIRECTORY

The two lanes share the same saved inputs. Only Meridian's layout and Markdown
stages run here. No OCR, page images, per-document reports or reference tuning.
"""

import argparse
import hashlib
import json
import logging
import sys
import warnings
from pathlib import Path
from statistics import fmean
from tempfile import TemporaryDirectory

if __package__:
    from . import geometry
else:
    import geometry

FIELDS = "overall nid teds mhs nid_s teds_s mhs_s".split()


def render(layout):
    chunks = []
    assigned = 0
    for page in layout["pages"]:
        words = []
        for word in page["words"]:
            b = word["bbox"]
            box = [b["x"], b["y"], b["x"] + b["w"], b["y"] + b["h"]]
            words.append(dict(id=len(words), text=word["text"], box=box))
        lines = [[b["x"], b["y"], b["x"] + b["w"], b["y"] + b["h"]] for b in page["rules"]]
        result = geometry.analyze(words, page["width"], page["height"], lines)
        assigned += result["diagnostics"]["assigned_words"]
        chunks.append(geometry.render_markdown(result))
    return "\n\n".join(chunks) + "\n", assigned


def summary(rows):
    out = {"requested": len(rows), "paired": sum(r["paired"] for r in rows)}
    for group, records in (("inclusive", rows), ("paired_only", [r for r in rows if r["paired"]])):
        means = {}
        for lane in ("stock", "meridian"):
            means[lane] = {}
            for field in FIELDS:
                values = [r[lane][field] for r in records if r[lane][field] is not None]
                means[lane][field] = round(100 * fmean(values), 7) if values else None
        means["applicable"] = {k: sum(r["stock"][k] is not None for r in records) for k in FIELDS}
        means["delta_points"] = {
            k: round(means["meridian"][k] - means["stock"][k], 7)
            if means["applicable"][k]
            else None
            for k in FIELDS
        }
        out[group] = means
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bench", type=Path)
    parser.add_argument("stock", type=Path)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    sys.path.insert(0, str((args.bench / "src").resolve()))
    import evaluator

    refs = sorted((args.bench / "ground-truth/markdown").glob("*.md"))
    if len(refs) != 200 or sum(int(r.stem) % 2 for r in refs) != 100:
        raise ValueError("expected 200 numeric DP-Bench IDs with balanced odd/even splits")
    args.out.mkdir(parents=True, exist_ok=False)
    logging.disable(logging.WARNING)
    warnings.filterwarnings("ignore")
    frozen = Path(geometry.__file__).read_bytes()
    inputs = hashlib.sha256()
    rows = []
    pages = assigned = 0
    with TemporaryDirectory(dir=args.out) as tmp:
        pred = Path(tmp) / "prediction.md"
        for ref in refs:
            md = args.stock / ref.name
            layout = md.with_suffix(".layout.json")
            paired = md.is_file() and layout.is_file()
            if md.is_file() != layout.is_file():
                raise ValueError("unmatched stock and layout exports")
            for path in (ref, md, layout):
                inputs.update(path.name.encode())
                if path.is_file():
                    inputs.update(hashlib.sha256(path.read_bytes()).digest())
            if paired:
                data = json.loads(layout.read_bytes())
                text, count = render(data)
                pages += len(data["pages"])
                assigned += count
                pred.write_text(text, encoding="utf-8")
            else:
                # The reference alone determines metric applicability.
                pred.write_text("", encoding="utf-8")
            a = evaluator._evaluate_single_document(ref.stem, ref, md if paired else pred)
            stock = a.to_json()["scores"]
            if paired:
                b = evaluator._evaluate_single_document(ref.stem, ref, pred)
                challenger = b.to_json()["scores"]
                if any((stock[k] is None) != (challenger[k] is None) for k in FIELDS):
                    raise ValueError("inconsistent metric applicability")
            else:
                stock = {k: 0.0 if v is not None else None for k, v in stock.items()}
                challenger = stock
            rows.append(
                dict(odd=int(ref.stem) % 2, paired=paired, stock=stock, meridian=challenger)
            )
            if len(rows) % 50 == 0:
                print("Evaluated", len(rows), "documents", flush=True)
    if Path(geometry.__file__).read_bytes() != frozen:
        raise RuntimeError("geometry changed during replay")
    result = dict(
        geometry_sha256=hashlib.sha256(frozen).hexdigest(),
        inputs_sha256=inputs.hexdigest(),
        evaluator_sha256=hashlib.sha256(Path(evaluator.__file__).read_bytes()).hexdigest(),
        pages=pages,
        assigned_words=assigned,
        missing_policy="zero on each applicable metric for absent pairs",
        scale=100,
        all=summary(rows),
        odd=summary([r for r in rows if r["odd"]]),
        even=summary([r for r in rows if not r["odd"]]),
    )
    (args.out / "summary.json").write_text(
        json.dumps(result, indent=2, allow_nan=False) + "\n", encoding="utf-8"
    )


if __name__ == "__main__":
    main()
