"""Evaluate printed-account queries on caller-supplied slice indices with sealed keys."""

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

from blake3 import blake3

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from arb_locked.prepare import amount, fingerprint, norm, require  # noqa: E402
from forensic_receipts.pipeline import lookup  # noqa: E402

SCALES = re.compile(r"\b(?:thousands?|millions?|billions?|trillions?)\b", re.I)


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def read(file):
    return json.loads(file.read_bytes())


def inside(word, box):
    b = word["bbox"]
    x, y = b["x"] + b["w"] / 2, b["y"] + b["h"] / 2
    return box[0] - 1 <= x <= box[2] + 1 and box[1] - 1 <= y <= box[3] + 1


def ink(words, ids):
    require(
        len(set(ids)) == len(ids) and all(type(i) is int and 0 <= i < len(words) for i in ids),
        "Invalid word reference",
    )
    return [words[i] for i in ids]


def printed(words, ids, box, label):
    parts = ink(words, ids)
    return (
        bool(parts)
        and all(inside(w, box) for w in parts)
        and norm("".join(w["text"] for w in parts)) == norm(label)
    )


def signed(words, c, box, expected):
    parts = [w for w in ink(words, c["words"]) if w["text"].strip() != "$"]
    if not parts or any(not inside(w, box) for w in parts):
        return False
    body = "".join(w["text"].strip() for w in sorted(parts, key=lambda x: x["bbox"]["x"]))
    try:
        v = amount(body)
        return v is not None and Decimal(v) == Decimal(expected) == Decimal(c["value"])
    except (ValueError, ArithmeticError):
        return False


def supported_scope(t, words, spec):
    # The LP extends the parent name. Require an entire title segment and source evidence.
    title = {norm(v) for v in t["title"].split("|")}
    company = norm(spec["entity"])
    proof = " ".join(w["text"] for w in ink(words, t["context_word_ids"]))
    issuer = company in title and company in norm(proof)
    units = {v.casefold() for v in SCALES.findall(t["unit"])}
    source_units = {v.casefold() for v in SCALES.findall(proof)}
    return issuer, units == source_units == {spec["unit"]}


def probe(idx, pages, spec, pn, ref, box, address):
    stats = Counter(attempts=1, targets=sum(x is not None for x in ref["values"]))
    try:
        answer = lookup(idx, ref["label"], row_address=address)
    except ValueError:
        stats["refused"] += 1
        return stats
    row, t = answer["row"], answer["scope"]
    stats.update(released=1, emitted=len(row["cells"]))
    require(
        answer["source"] == idx["source_blake3"] and answer["layout"] == idx["layout_blake3"],
        "Lookup changed identity",
    )
    words = pages[pn]
    if (
        row["page"] != pn
        or t["page"] != pn
        or norm(row["label"]) != norm(ref["label"])
        or not printed(words, row["label_words"], box, ref["label"])
    ):
        stats["wrong_owner"] += 1
        return stats
    issuer, scale = supported_scope(t, words, spec)
    stats.update(issuer_verified=int(issuer), scale_verified=int(scale))
    cells = row["cells"]
    used = set()
    periods = spec["years"]
    for col, (value, bounds) in enumerate(zip(ref["values"], ref["boxes"], strict=True)):
        hits = [c for c in cells if c["year"] == periods[col]]
        if value is None:
            stats["claimed_absent"] += len(hits)
            continue
        if len(hits) != 1:
            stats["period_cardinality"] += 1
            continue
        c = hits[0]
        if (
            c["column"] != col
            or c["review"]
            or used.intersection(c["words"])
            or not signed(words, c, bounds, value)
        ):
            stats["unsupported"] += 1
            continue
        used.update(c["words"])
        stats["signed_exact"] += 1
        if issuer and scale:
            stats["scoped_exact"] += 1
    stats["complete_signed"] = int(stats["signed_exact"] == stats["targets"] == stats["emitted"])
    stats["complete_scoped"] = int(stats["complete_signed"] and issuer and scale)
    return stats


def evaluate(root, layouts, indices):
    manifest = read(HERE / "inputs.json")
    truth, labels = (read(root / (k + ".json")) for k in ("truth", "label_boxes"))
    require(
        fingerprint(truth) == manifest["truth"] and fingerprint(labels) == manifest["label_boxes"],
        "Unregistered keys",
    )
    records = {}
    totals = Counter()
    probes = []
    for name, spec in manifest["sources"].items():
        path = indices / (name + ".json")
        raw = (layouts / (name + ".layout.json")).read_bytes()
        doc, idx = json.loads(raw), read(path)
        require(blake3(raw).hexdigest() == idx["layout_blake3"], "Layout mismatch")
        source = blake3((root / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
        require(source == doc["source_blake3"] == idx["source_blake3"], "Source mismatch")
        pages = {p["number"]: p["words"] for p in doc["pages"]}
        require(
            len(pages) == len(doc["pages"]) == len(spec.get("panels", [spec])), "Page inventory"
        )
        for pn, words in pages.items():
            key = name if len(pages) == 1 else f"{name}@{pn}"
            require(truth[key]["source_blake3"] == source, "Wrong reference")
            stats = Counter()
            for row, box in zip(truth[key]["rows"], labels[key], strict=True):
                # Select a unique address by account geometry without consulting amounts.
                found = [
                    r["address"]
                    for r in idx["rows"]
                    if r["page"] == pn
                    and norm(r["label"]) == norm(row["label"])
                    and printed(words, r["label_words"], box, row["label"])
                ]
                if len(found) == 1:
                    stats.update(probe(idx, pages, spec, pn, row, box, found[0]))
                else:
                    stats.update(unaddressable=1, targets=sum(x is not None for x in row["values"]))
            records[key] = dict(index=digest(path), stats=stats)
            totals.update(stats)
        for i, q in enumerate(manifest["queries"]):
            if q["present"] == name:
                res = probe(
                    idx, pages, spec, 1, truth[name]["rows"][q["row"]], labels[name][q["row"]], None
                )
                probes.append(dict(query=i, source=name, present=True, stats=res))
            elif q["absent"] == name:
                try:
                    lookup(idx, q["label"])
                except ValueError:
                    released = False
                else:
                    released = True
                probes.append(dict(query=i, source=name, present=False, released=released))
    require(
        records.keys() == truth.keys() and len(probes) == 2 * len(manifest["queries"]),
        "Incomplete panel",
    )
    return dict(
        records=records,
        totals=totals,
        queries=probes,
        script=digest(Path(__file__)),
        manifest=digest(HERE / "inputs.json"),
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for required in ("root", "layouts", "indices"):
        ap.add_argument("--" + required, type=Path, required=True)
    print(json.dumps(evaluate(**vars(ap.parse_args())), sort_keys=True, indent=2))
