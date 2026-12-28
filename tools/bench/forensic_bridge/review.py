"""Build a review queue of physically disjoint native assignments.

The original projection and all its holds stay on disk. This output is a
separate, explicitly unapproved view for inspection and retrospective scoring.
No reference data or benchmark identifiers enter this routine.
"""

import argparse
import hashlib
import json
import os
import subprocess
from collections import Counter
from decimal import Decimal
from pathlib import Path

import bridge

p = bridge.physical
reader = bridge.reader


def key(page, label, path):
    return page, reader.norm(label), tuple(map(reader.norm, path))


def bind(page, ids, s):
    if not ids or len(ids) != len(set(ids)):
        return False
    return reader.norm(reader.bound(page, ids)) == reader.norm(s) and bool(s.strip())


def native_review(page, native, used, keys, stats):
    """Require printed evidence for each level, the stub and the amount."""
    ls, which = bridge.geometry.row_index(page)
    for t in native:
        if t["page"] != page["number"] or t["header_source"] != "layout":
            continue
        cells = {(r["row"], c["col"]): c for r in t["records"] for c in r["cells"]}
        cols = {}
        for col in t["columns"]:
            path = col["path"]
            if not path or col["inferred_cells"]:
                continue
            ids = [cells.get(tuple(ref), {}).get("words", []) for ref in col["header_cells"]]
            if len(path) != len(ids) or not all(
                bind(page, g, s) for g, s in zip(ids, path, strict=True)
            ):
                continue
            cols[col["col"]] = (path, ids)
        if not cols:
            continue
        headings = Counter(tuple(map(reader.norm, path)) for path, _ in cols.values())
        rows = []
        for r in t["records"]:
            if r["role"] == "header" or r["label_col"] is None:
                continue
            label = cells.get((r["row"], r["label_col"]), {})
            stub = label.get("words", [])
            if not bind(page, stub, label.get("text", "")):
                continue
            figures = {f["col"]: f for f in r["figures"] if f["col"] > r["label_col"]}
            out = dict(
                label=reader.bound(page, stub),
                label_word_ids=stub,
                ordinal_word_ids=[],
                prefix="",
                values=[],
                word_ids=[],
                formats=[],
                native_row=r["row"],
            )
            for k, (path, levels) in cols.items():
                for name, empty in (("values", None), ("word_ids", []), ("formats", None)):
                    out[name].append(empty)
                if k not in figures:
                    continue
                f = figures[k]
                ids = [i for u in f["parts"] for i in cells[(r["row"], u)].get("words", [])]
                if not ids or used.intersection(ids):
                    continue
                stats["uncited_native"] += 1
                owner = key(t["page"], out["label"], path)
                if headings[owner[-1]] != 1 or owner in keys:
                    stats["owner_held"] += 1
                    continue
                if (
                    len(set(ids)) != len(ids)
                    or set(ids).intersection(stub)
                    or any(set(ids).intersection(g) for g in levels)
                ):
                    stats["invalid_evidence"] += 1
                    continue
                words = [page["words"][i]["text"].strip() for i in ids]
                # Detached signs need a physical proof of both cell sides.
                # Keep that work with the geometry arm. A lone currency
                # token immediately preceding one intact number is admissible.
                if len(words) != 1 and not (
                    len(words) == 2 and len(words[0]) == 1 and words[0] in p.CURRENCY
                ):
                    stats["fragment_held"] += 1
                    continue
                amount = p.parse("".join(words))
                if not amount or amount[0] is None or Decimal(amount[0]) != Decimal(f["decimal"]):
                    stats["value_held"] += 1
                    continue
                if len({which.get(i) for i in ids}) != 1 or any(i not in which for i in ids):
                    stats["line_held"] += 1
                    continue
                # Avoid any intervening operand between the glyphs.
                line = ls[which[ids[-1]]]
                order = p.ids(line)
                at = order.index(ids[0])
                if order[at : at + len(ids)] != ids:
                    stats["line_held"] += 1
                    continue
                out["values"][-1], out["formats"][-1] = amount
                out["word_ids"][-1] = ids
                used.update(ids)
                keys.add(owner)
            if any(v is not None for v in out["values"]):
                rows.append(out)
        if not rows:
            continue
        item = dict(
            id="review-" + str(t["element"]),
            page=t["page"],
            header_page=t["page"],
            title="",
            unit="",
            context_word_ids=[],
            held_word_ids=[],
            columns=[[reader.bound(page, g) for g in groups] for _, groups in cols.values()],
            header_word_ids=[groups for _, groups in cols.values()],
            rows=rows,
            review=["native_supplement", "human_review_required", *t["review"]],
        )
        bridge.defense.guard([item], ls, stats)
        count = len(bridge.claims(item))
        if count:
            stats["queued"] += count
            yield item


def build(doc, native, base, stats):
    # Preserve original IDs and check references. Candidate rows never
    # participate in the base arithmetic or cross-page conflict checks.
    if "withheld" not in base:
        raise ValueError("Need complete-path reader")
    keys = {
        key(t["page"], row["label"], path)
        for t in base["tables"]
        for row in t["rows"]
        for path, v in zip(t["columns"], row["values"], strict=True)
        if v is not None
    }
    tables = list(base["tables"])
    for page in doc["pages"]:
        original = [t for t in tables if t["page"] == page["number"]]
        taken = {k for t in original for k in bridge.owned(t)}
        # An explicit ambiguity concerning a sign remains a hold.
        taken.update(
            k
            for t in original + base["withheld"]
            if t["page"] == page["number"] and "ambiguous_sign" in t["review"]
            for ids in t["held_word_ids"]
            for k in ids
        )
        if (
            len(page["words"]) > p.MAX_WORDS
            or len(page["rules"]) > p.MAX_WORDS
            or any(n == page["number"] for n, _ in base["limits"])
        ):
            continue
        tables.extend(native_review(page, native["tables"], taken, keys, stats))
    out = dict(
        base,
        tables=tables,
        withheld=[],
        policy="human_review_only",
        base_withheld_tables=len(base["withheld"]),
    )
    reader.verified(doc, out)
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    for name in ("layouts", "pdfs", "run", "binary", "dest"):
        ap.add_argument(name, type=Path)
    a = ap.parse_args()
    os.umask(0o077)
    a.dest.mkdir()
    locked = json.loads(a.run.with_suffix(".json").read_bytes())

    def identities():
        return {
            f.name: reader.sha(f)
            for f in (
                Path(__file__),
                a.binary,
                *(Path(m.__file__) for m in (bridge, bridge.geometry, bridge.defense, reader, p)),
            )
        }

    pins = identities()
    if any(v != locked["inputs"].get(k) for k, v in pins.items() if k != Path(__file__).name):
        raise ValueError("Changed dependencies")
    stats = Counter()
    digest = hashlib.sha256()
    output = hashlib.sha256()
    for name, file, h, doc in reader.load_data(a.layouts, a.pdfs):
        basefile = a.run / "bridge" / (name + ".json")
        data = basefile.read_bytes()
        digest.update(hashlib.sha256(data).digest())
        base = json.loads(data)
        native = json.loads(
            subprocess.check_output(
                [a.binary.resolve(), "records", file, "--expect-layout", h], timeout=60
            )
        )
        if any(
            r["source_blake3"] != doc["source_blake3"] or r["layout_blake3"] != h
            for r in (native, base)
        ):
            raise ValueError("Mismatched source")
        result = build(doc, native, base, stats)
        result["base_sha256"] = hashlib.sha256(data).hexdigest()
        encoded = (json.dumps(result, ensure_ascii=False, sort_keys=True) + "\n").encode()
        (a.dest / (name + ".json")).write_bytes(encoded)
        output.update(hashlib.sha256(encoded).digest())
    if digest.hexdigest() != locked["output_sets"]["bridge"] or pins != identities():
        raise ValueError("Changed run")
    print(
        json.dumps(
            dict(stats=stats, pins=pins, source=digest.hexdigest(), output=output.hexdigest()),
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
