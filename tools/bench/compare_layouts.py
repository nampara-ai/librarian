#!/usr/bin/env python3
"""Find table discrepancies between two Librarian exports of the same PDF."""

import argparse
from collections import Counter
import json
import math
from pathlib import Path
import re
import unicodedata


def norm(text):
    return "".join(unicodedata.normalize("NFKC", text).split())


def numeric(text):
    return any(ch.isnumeric() for ch in text)


def checked(condition):
    if not condition:
        raise ValueError("incompatible or invalid export")


def integer(n, minimum=0):
    checked(type(n) is int and minimum <= n <= 2**32 - 1)
    return n


def exported(layout):
    checked(re.fullmatch(r"[a-f0-9]{64}", layout["source_blake3"]))
    doc = layout["document"]
    checked(doc["schema"] == "librarian-layout-v2" and doc["format"] == "pdf")
    pages = {}
    for p in doc["pages"]:
        number = integer(p["number"], 1)
        dims = (p["width"], p["height"])
        checked(
            all(type(x) in (int, float) and math.isfinite(x) and x > 0 for x in dims)
        )
        checked(number not in pages)
        pages[number] = (dims, [])
    checked(pages)
    for elem in doc["elements"]:
        number = integer(elem["page"], 1)
        checked(number in pages)
        if elem.get("role") == "table" or elem.get("cells"):
            pages[number][1].append(elem)
    return pages


def anchors(table):
    cells = {}
    if table is None:
        return cells
    for c in table.get("cells", []):
        key = integer(c["row"]), integer(c["col"])
        checked(key not in cells)
        checked(isinstance(c["text"], str))
        for attr in ["rowspan", "colspan"]:
            integer(c.get(attr, 1), 1)
        checked(type(c.get("header", False)) is bool)
        cells[key] = c
    return cells


def shape(table):
    if table is None:
        return None
    return integer(table.get("rows", 0)), integer(table.get("cols", 0))


def shared_words(layout):
    result = {}
    for p in layout.get("pages", []):
        n = integer(p["number"], 1)
        checked(n not in result)
        # Word indices are local to an export and comparable only under this condition.
        result[n] = [(w["text"], w["bbox"]) for w in p.get("words", [])]
    return result


def differences(a, b, shared):
    if a is None or b is None:
        kinds = ["absent"]
    else:
        kinds = []
        if tuple(a.get(k, 1) for k in ("rowspan", "colspan")) != tuple(
            b.get(k, 1) for k in ("rowspan", "colspan")
        ):
            kinds.append("span")
        if a.get("header", False) != b.get("header", False):
            kinds.append("header")
        if norm(a["text"]) != norm(b["text"]):
            kinds.append("text")
        if shared and a.get("words", []) != b.get("words", []):
            kinds.append("placement")
    x, y = (c["text"] if c else "" for c in (a, b))
    if numeric(x) or numeric(y):
        # Preserve number boundaries even when benchmark whitespace normalization collapses them.
        if any(k != "header" for k in kinds) or x.split() != y.split():
            kinds.append("numeric")
    return kinds


def compare(left, right):
    checked(left["source_blake3"] == right["source_blake3"])
    a, b = exported(left), exported(right)
    checked(a.keys() == b.keys())
    wa, wb = shared_words(left), shared_words(right)
    pages = []
    for number in sorted(a):
        (dims, x), (dims2, y) = a[number], b[number]
        checked(dims == dims2)
        shared = bool(wa.get(number)) and wa[number] == wb.get(number)
        issues = []
        counts = Counter()
        compared = 0
        for k in range(max(len(x), len(y))):
            first = x[k] if k < len(x) else None
            second = y[k] if k < len(y) else None
            if shape(first) != shape(second):
                counts["shape"] += 1
                issues.append({"table": k, "kinds": ["shape"]})
            aa, bb = anchors(first), anchors(second)
            compared += bool(aa and bb)
            for i, j in sorted(aa.keys() | bb.keys()):
                kinds = differences(aa.get((i, j)), bb.get((i, j)), shared)
                if kinds:
                    counts.update(kinds)
                    issues.append({"table": k, "row": i, "col": j, "kinds": kinds})
        state = (
            "human_review"
            if issues
            else (
                "agreement_unverified"
                if compared == len(x) and compared
                else "unassessed"
            )
        )
        pages.append(
            dict(
                page=number,
                status=state,
                tables=[len(x), len(y)],
                shared_word_index=shared,
                counts=dict(counts),
                differences=issues,
            )
        )
    return dict(pages=pages, counts=dict(Counter(p["status"] for p in pages)))


def load(path):
    with path.open(encoding="utf-8") as stream:
        return json.load(stream)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("left", type=Path)
    p.add_argument("right", type=Path)
    args = p.parse_args()
    try:
        result = compare(load(args.left), load(args.right))
    except (
        TypeError,
        ValueError,
        KeyError,
        IndexError,
        AttributeError,
        OSError,
        OverflowError,
        RecursionError,
    ):
        p.exit(
            2,
            "Cannot compare malformed or incompatible exports. Human review required.\n",
        )
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
