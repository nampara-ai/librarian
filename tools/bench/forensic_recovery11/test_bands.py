"""Prepare and score painted controls on two private Assurant sources.

Use --prepare with the initial reader first. Run frozen.sh on WORK/bands
into WORK/bandsnative. Supply the same arguments without --prepare for replay.
"""

import argparse
import importlib.util
import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import fitz
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_recovery11 import bands as active  # noqa: E402

pipeline = active.pipeline
CHOICES = (("header", "h4", ""), ("newheaders", "r6", "rep"))


def read(p):
    return json.loads(p.read_bytes())


def load(root, name):
    raw = (root / "layouts" / (name + ".layout.json")).read_bytes()
    doc = json.loads(raw)
    rep = read(root / "result/reports" / (name + ".json"))
    idx, _ = pipeline.select(doc, rep, blake3(raw).hexdigest(), Counter())
    return doc, idx


def alterations(bands, path, doc, idx, folder, name, prepare):
    context = bands.audit(doc, idx, path, Counter())
    [r] = [r for r in context["rows"] if r.get("painted_cells")]
    page = r["page"] - 1
    paper = pipeline.cash.custody.Paper(doc["pages"][page])
    label = paper.lines[paper.which[r["label_words"][0]]]
    cells = paper.lines[paper.which[r["cells"][0]["words"][0]]]
    y = (label[0].y + cells[0].y) / 2
    proof = r["painted_cells"]
    x0, x1 = proof["boxes"][0][0], proof["boxes"][-1][1]
    top, end = proof["bounds"]
    results = {}
    for op, low, high, light in [
        ("mask", top, end, 1),
        ("bar", y - 1.5, y + 1.5, 0),
        ("white", y - 2, y + 2, 1),
    ]:
        key = name + op
        new = folder / "bands/pdfs" / (key + ".pdf")
        with fitz.open(path) as orig:
            orig[page].draw_rect((x0, low, x1, high), fill=(light,) * 3, color=None)
            payload = orig.tobytes(no_new_id=True)
        if prepare:
            with new.open("xb") as f:
                f.write(payload)
            continue
        if payload != new.read_bytes():
            raise ValueError("Altered source differs")
        layout, prior = load(folder / "bandsnative", key)
        stats = Counter()
        checked = bands.audit(layout, prior, new, stats)
        item = results[op] = dict(source=layout["source_blake3"], counts=stats, returned=0)
        if op == "mask":
            with fitz.open(new) as pdf:
                bitmap = pdf[page].get_pixmap(
                    clip=fitz.Rect(x0 + 1, top + 1, x1 - 1, end - 1),
                    matrix=fitz.Matrix(3, 3),
                    colorspace=fitz.csGRAY,
                )
                item.update(samples=len(bitmap.samples), darkest=min(bitmap.samples))
                if item["darkest"] != 255:
                    raise ValueError("Incomplete overpaint")
        for q in checked["rows"]:
            if q["page"] != page + 1 or q["label"] != r["label"]:
                continue
            try:
                result = pipeline.lookup(checked, q["label"], row_address=q["address"])
            except ValueError:
                continue
            item["returned"] += len(result["row"]["cells"])
    return r, results


def edits(bands, doc, idx, path, accepted):
    output = {}
    for op in ("duplicate", "swap_years", "change_amount", "additional_hold"):
        supplied = deepcopy(idx)
        r = next(v for v in supplied["rows"] if v["address"] == accepted["address"])
        if op == "duplicate":
            r["cells"].append(deepcopy(r["cells"][0]))
        elif op == "swap_years":
            meta = supplied["tables"][r["table"]]
            meta["columns"].reverse()
            for cell in r["cells"]:
                cell["year"] = pipeline.ledger.annual(meta["columns"][cell["column"]])
        elif op == "change_amount":
            r["cells"][0]["value"] = "123456789"
        else:
            r["cells"][0]["review"].append("unclaimed_sign")
        try:
            out = bands.audit(doc, supplied, path, Counter())
            query = pipeline.lookup(out, r["label"], row_address=r["address"])
        except ValueError:
            output[op] = 0
        else:
            output[op] = len(query["row"]["cells"])
    return output


def run(work, archive, prepare, reader):
    bands = active
    if reader:
        spec = importlib.util.spec_from_file_location("reference_bands", reader)
        bands = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(bands)
    if prepare:
        (work / "bands/pdfs").mkdir(parents=True, mode=0o700)
    output = {}
    for group, name, extra in CHOICES:
        doc, idx = load(archive / "main" / group, name)
        path = archive / "header" / extra / "study/pdfs" / (name + ".pdf")
        accepted, tests = alterations(bands, path, doc, idx, work, name, prepare)
        if prepare:
            continue
        output[name] = dict(
            original=doc["source_blake3"],
            clean=len(accepted["cells"]),
            native=tests,
            injected=edits(bands, doc, idx, path, accepted),
        )
    return dict(
        reader=pipeline.ledger.reader.sha(Path(bands.__file__)),
        script=pipeline.ledger.reader.sha(Path(__file__)),
        results=output,
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--work", type=Path, required=True)
    cli.add_argument("--archive", type=Path, required=True)
    cli.add_argument("--prepare", action="store_true")
    cli.add_argument("--reader", type=Path)
    print(json.dumps(run(**vars(cli.parse_args())), sort_keys=True, indent=2))
