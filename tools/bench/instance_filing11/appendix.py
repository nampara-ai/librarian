"""Independently check four additional lines with currency inside parentheses."""

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

sys.path.insert(0, str(MANIFEST.parents[1]))
from arb_locked.prepare import compact, poppler  # noqa: E402
from instance_pages.prepare import bounds  # noqa: E402

LOCK = MANIFEST.with_name("appendix.json")


def read(path):
    return json.loads(path.read_bytes())


def number(text):
    match = re.fullmatch(r"(\()?\$(\d+)(?(1)\))", text)
    require(match, "Currency spelling")
    return ("-" if match[1] else "") + match[2]


def transcribe(path, page_no, cut):
    lines, points, _, _ = poppler(path, page_no)
    with pymupdf.open(path) as doc:
        items = doc[page_no - 1].get_text("words")
    rows = []
    for top in (571, 583, 608, 620):
        line = sorted(w for w in items if abs(w[1] - top) < 2)
        require(compact("".join(w[4] for w in line)) in lines, "Line disagreement")
        labels = [w for w in line if (w[0] + w[2]) / 2 < cut[0]]
        cells = []
        for left, right in zip(cut, cut[1:] + [600], strict=True):
            [w] = [w for w in line if left < (w[0] + w[2]) / 2 < right]
            raw = "".join(
                t
                for _, t in sorted(
                    (x, t)
                    for x, y, t in points
                    if left < x < right and abs(y - (w[1] + w[3]) / 2) < 4
                )
            )
            require(raw == w[4], "Physical amount disagreement")
            cells.append((number(raw), bounds([w])))
        rows.append(dict(label=" ".join(w[4] for w in labels), box=bounds(labels), cells=cells))
    return rows


def reference(root):
    spec = read(MANIFEST)["sources"]["c0"]
    raw = root / "raw/c0.pdf"
    page = root / "pdfs/c0.pdf"

    require(hashlib.sha256(raw.read_bytes()).hexdigest() == spec["sha256"], "Source disagreement")
    rows = transcribe(raw, spec["page"], spec["cuts"])
    require(rows == transcribe(page, 1, spec["cuts"]), "Slice disagreement")
    return rows, dict(
        source_blake3=blake3(page.read_bytes()).hexdigest(),
        key=fingerprint(rows),
        rows=len(rows),
        amounts=sum(len(r["cells"]) for r in rows),
        negative=sum(v.startswith("-") for r in rows for v, _ in r["cells"]),
    )


def evaluate(root, layouts, indices):
    from instance_receipts10 import lookup as q

    rows, record = reference(root)
    require(record == read(LOCK), "Unregistered reference")
    raw = (layouts / "c0.layout.json").read_bytes()
    doc = json.loads(raw)
    idx = read(indices / "c0.json")
    require(
        blake3(raw).hexdigest() == idx["layout_blake3"]
        and record["source_blake3"] == idx["source_blake3"] == doc["source_blake3"],
        "Binding",
    )
    words = doc["pages"][0]["words"]
    spec = read(MANIFEST)["sources"]["c0"]
    counts = Counter(targets=record["amounts"], exact=0, scoped=0, negative_exact=0, emitted=0)
    for ref in rows:
        hits = [
            r
            for r in idx["rows"]
            if q.norm(r["label"]) == q.norm(ref["label"])
            and q.printed(words, r["label_words"], ref["box"], ref["label"])
        ]
        if len(hits) != 1:
            counts["unaddressable"] += 1
            continue
        try:
            answer = q.lookup(idx, ref["label"], row_address=hits[0]["address"])
        except ValueError:
            counts["refused"] += 1
            continue
        require(
            answer["row"] == hits[0]
            and answer["source"] == idx["source_blake3"]
            and answer["layout"] == idx["layout_blake3"]
            and answer["row"]["page"] == answer["scope"]["page"] == 1,
            "Wrong returned row",
        )
        scoped = all(q.supported_scope(answer["scope"], words, spec))
        cells = answer["row"]["cells"]
        counts["emitted"] += len(cells)
        if len(cells) > len(ref["cells"]):
            counts["extra"] += len(cells) - len(ref["cells"])
            continue
        used = set()
        for col, (amount, rect) in enumerate(ref["cells"]):
            selected = [
                cell
                for cell in cells
                if cell["column"] == col and cell["year"] == spec["years"][col]
            ]
            if len(selected) != 1:
                counts["unassigned"] += 1
                continue
            cell = selected[0]
            ink = q.ink(words, cell["words"])
            raw_ink = "".join(w["text"] for w in sorted(ink, key=lambda w: w["bbox"]["x"]))
            raw_ref = ("($" + amount[1:] + ")") if amount.startswith("-") else "$" + amount
            if (
                cell["review"]
                or used.intersection(cell["words"])
                or not ink
                or not all(q.inside(w, rect) for w in ink)
                or raw_ink != raw_ref
                or Decimal(cell["value"]) != Decimal(amount)
            ):
                counts["unsupported"] += 1
                continue
            used.update(cell["words"])
            counts.update(exact=1, scoped=int(scoped), negative_exact=int(amount.startswith("-")))
    return dict(
        reference=record,
        counts=counts,
        index=q.digest(indices / "c0.json"),
        script=q.digest(Path(__file__)),
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("root", type=Path)
    ap.add_argument("--layouts", type=Path)
    ap.add_argument("--indices", type=Path)
    args = ap.parse_args()
    if args.layouts or args.indices:
        require(args.indices and args.layouts, "Incomplete lookup arguments")
        result = evaluate(**vars(args))
    else:
        result = reference(args.root)[1]
    print(json.dumps(result, sort_keys=True, indent=2))
