"""Native PDF control for merged headers, sparse rows and missing interior rules.

Run outside the checkout. Only the generator reads the seed. Each input has an
independent manifest of labels, exact decimal amounts, addresses and spans.
Closed grids with full internal strokes are the unmerged negative control.
"""

import argparse
import json
import random
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from reportlab.pdfgen.canvas import Canvas

CASES = ("plain", "flat", "group", "sparse", "short", "broken", "shifted", "ragged")
LABELS = (
    "Payroll",
    "Materials",
    "Rent",
    "Fees",
    "Training",
    "Utilities",
    "Fuel",
    "Supplies",
)
REGIONS = ("North", "South", "East", "West")


def generate(path, case, variant):
    rng = random.Random(f"{variant}-clerk")  # noqa: S311 - a reproducible synthetic page
    groups, width = 2 + variant % 2, 2 + variant // 4
    size = groups * width
    merged = case not in {"flat", "plain"}
    depth = 1 if case == "plain" else 2
    rows = len(LABELS) + depth
    labels = rng.sample(LABELS, len(LABELS))
    years = [str(2025 - i) for i in range(width)]
    height = rng.randint(23, 32)
    xs = [36, 153]
    for _col in range(size):
        xs.append(xs[-1] + rng.randint(72, 89))
    ys = [540 - i * height for i in range(rows + 1)]
    canvas = Canvas(str(path), pagesize=(xs[-1] + 40, 610), invariant=1)
    canvas.setLineWidth(0.55 + 0.15 * (variant % 3))
    cells = []
    amounts = {}
    for i, y in enumerate(ys):
        for j in range(size + 1):
            if i == 1 and j == 0 and merged:
                continue
            if i == depth + 3 and j == 2 and case == "broken":
                continue
            canvas.line(xs[j], y, xs[j + 1], y)
    for j, x in enumerate(xs):
        for i in range(rows):
            if i == 0 and j and (j - 1) % width and merged:
                continue
            if i == depth + 4 and j == 3 and case == "ragged":
                continue
            inset = 2.4 if case == "short" and j and j < size + 1 else 0
            canvas.line(x, ys[i] - inset, x, ys[i + 1] + inset)

    def put(i, j, text, nr=1, nc=1):
        cells.append([i, j, nr, nc, text])
        y = (ys[i] + ys[i + nr]) / 2 - 3
        canvas.setFont("Helvetica-Bold" if i < depth else "Helvetica", 10)
        if not j or (nc > 1 and case == "shifted"):
            canvas.drawString(xs[j] + 6, y, text)
        elif i < depth:
            canvas.drawCentredString((xs[j] + xs[j + nc]) / 2, y, text)
        else:
            canvas.drawRightString(xs[j + 1] - 7, y, text)

    put(0, 0, "Account", depth if merged else 1)
    if case == "flat":
        put(1, 0, "Period")
    for col in range(size):
        region = REGIONS[col // width]
        if merged and col % width == 0:
            put(0, col + 1, region, nc=width)
        if case == "flat":
            put(0, col + 1, region)
        leaf = years[col % width] if depth == 2 else str(2025 - col)
        put(depth - 1, col + 1, leaf)
        for row, label in enumerate(labels):
            if case == "sparse" and (row + col) % 3:
                continue
            value = 1100 + row * 100 + col
            printed = f"{value:,}.25"
            negative = (row + 2 * col) % 5 == 1
            if negative:
                printed = f"({printed})"
            put(row + depth, col + 1, printed)
            key = f"{-value if negative else value}.25"
            headings = [region, leaf] if depth == 2 else [leaf]
            amounts[key] = [row + depth, col + 1, label, headings]
    for row, label in enumerate(labels):
        put(row + depth, 0, label)
    canvas.showPage()
    canvas.save()
    return {
        "source": blake3(path.read_bytes()).hexdigest(),
        "case": case,
        "cells": cells,
        "amounts": amounts,
    }


def make(path):
    pdf = path / "pdfs"
    pdf.mkdir(parents=True)
    cases = {}
    for i, case in enumerate(CASES):
        for j in range(8):
            name = f"folio{i + 8 * j:03d}"
            cases[name] = generate(pdf / (name + ".pdf"), case, j)
    raw = json.dumps(cases, sort_keys=True).encode()
    (path / "reference.json").write_bytes(raw)
    print(sha256(raw).hexdigest())


def count(layout, table, expected):
    cells = {
        (
            cell["row"],
            cell["col"],
            cell.get("rowspan", 1),
            cell.get("colspan", 1),
            cell["text"],
        )
        for cell in layout["cells"]
    }
    truth = {tuple(cell) for cell in expected["cells"]}
    spans = {t for t in truth if max(t[2:4]) > 1}
    predicted = {t for t in cells if max(t[2:4]) > 1}
    result = Counter(
        exact=int(cells == truth and len(cells) == len(layout["cells"])),
        correct_spans=len(spans & predicted),
        extra_spans=len(predicted - spans),
    )
    headings = {c["col"]: c["path"] for c in table["columns"]}
    seen = set()
    for row in table["records"]:
        names = {c["col"]: c["text"] for c in row["cells"]}
        for f in row["figures"]:
            value = f["decimal"]
            if value not in expected["amounts"]:
                result["other_figures"] += 1
                continue
            i, j, label, path = expected["amounts"][value]
            if value in seen:
                result["duplicates"] += 1
                continue
            seen.add(value)
            correct = row["row"] == i and f["col"] == j
            result["placed"] += correct
            name = names.get(row["label_col"])
            actual = headings.get(f["col"], [])
            if not (name and actual):
                result["unassigned"] += 1
            elif name == label and actual == path and correct:
                result["linked"] += 1
            elif name == label and actual == path[-len(actual) :] and correct:
                result["partial"] += 1
            else:
                result["conflicts"] += 1
    return result


def evaluate(path, layouts, cli):
    raw = (path / "reference.json").read_bytes()
    if (
        sha256(raw).hexdigest()
        != "19a02bab4f9c6df15bca6ed9b79cffce0ce94a431b50f61b7da61521728a4d48"
    ):
        raise ValueError("Grid controls changed")
    expected = json.loads(raw)
    stats = {case: Counter() for case in CASES}
    receipts = (layouts / "librarian-parse.jsonl").read_text().splitlines()
    for line in receipts:
        receipt = json.loads(line)
        key = receipt["name"]
        sample = expected.pop(key)
        totals = stats[sample["case"]]
        totals.update(
            pages=1,
            values=len(sample["amounts"]),
            spans=sum(max(c[2:4]) > 1 for c in sample["cells"]),
        )
        info = receipt["result"]
        if (
            receipt["status"] != "parsed"
            or info["attempts"] != 1
            or info.get("note")
            or info.get("already_parsed")
        ):
            raise ValueError("Parse failed or skipped")
        file = layouts / (key + ".layout.json")
        doc = json.loads(file.read_bytes())
        if (
            doc["source_blake3"] != sample["source"]
            or blake3((path / "pdfs" / (key + ".pdf")).read_bytes()).hexdigest()
            != sample["source"]
        ):
            raise ValueError("Source changed")
        records = json.loads(
            subprocess.check_output(
                [cli, "records", file, "--expect-layout", info["layout_blake3"]]
            )
        )
        grid = [e for e in doc["document"]["elements"] if e["role"] == "table"]
        if len(grid) == len(records["tables"]) == 1:
            totals.update(count(grid[0], records["tables"][0], sample))
        else:
            totals["split_or_missing"] += 1
    if expected:
        raise ValueError("Missing receipts")
    print(json.dumps(stats, sort_keys=True, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--layouts", type=Path)
    parser.add_argument("--cli", type=Path)
    args = parser.parse_args()
    if args.layouts and args.cli:
        evaluate(args.folder, args.layouts, args.cli)
    elif not args.layouts and not args.cli:
        make(args.folder)
    else:
        parser.error("--layouts and --cli must be supplied together")
