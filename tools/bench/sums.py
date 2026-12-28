#!/usr/bin/env python3
"""Measure what the sums of tables prove, and what they notice.

usage: sums.py --program TABLE_SUMS SOURCE [--seed N]

TABLE_SUMS is the example `table_sums` of librarian-core. SOURCE is a folder of
`*.layout.json` files, or a file with one table to a line: `cells`, a list of
[row, row after the last, column, column after the last, 1 in a header, text].

Three runs over the same tables:
  as they are   how many amounts a sum proves, and the sums that do not come out
  random        every digit is drawn anew, so that every proof is an accident
  one digit     one digit of one amount is changed, twice for each table: how
                often the parser notices, and how often its other reading is right
"""
import argparse
import collections
import json
import random
import re
import subprocess
from pathlib import Path


def tables(source):
    if source.is_file():
        for line in source.open(encoding="utf-8"):
            yield json.loads(line)["cells"]
        return
    for path in sorted(source.glob("*.layout.json")):
        for element in json.loads(path.read_text(encoding="utf-8"))["document"]["elements"]:
            if element["role"] == "table":
                yield [
                    [
                        cell["row"],
                        cell["row"] + cell.get("rowspan", 1),
                        cell["col"],
                        cell["col"] + cell.get("colspan", 1),
                        int(cell.get("header", False)),
                        cell["text"],
                    ]
                    for cell in element["cells"]
                ]


def ask(program, found):
    lines = "".join(json.dumps({"cells": cells}) + "\n" for cells in found)
    run = subprocess.run([program], input=lines, capture_output=True, text=True, check=True)
    return [json.loads(line) for line in run.stdout.splitlines()]


def count(name, results):
    results = [r for r in results if r]
    amounts = sum(r["amounts"] for r in results)
    proved = sum(len(r["proved"]) for r in results)
    broken = [len(r.get("broken", [])) for r in results]
    print(
        f"{name}: {len(results)} tables with {amounts} amounts, {proved} proved "
        f"({100 * proved / max(amounts, 1):.2f} %) in {sum(bool(r['proved']) for r in results)} tables, "
        f"{sum(broken)} broken sums in {sum(b > 0 for b in broken)} tables"
    )


def amounts(cells):
    """Cells of one row and one column below the header that hold digits."""
    return [
        at
        for at, (row, below, col, after, header, text) in enumerate(cells)
        if not header and below - row == 1 and after - col == 1
        and re.fullmatch(r"[^\w%]*(?:[A-Z]{1,3}[^\w%]*)?\d[\d.,'\s]*[^\w%]*", text)
    ]


def main():
    options = argparse.ArgumentParser(usage=__doc__, add_help=True)
    options.add_argument("--program", required=True)
    options.add_argument("--seed", type=int, default=1)
    options.add_argument("source", type=Path)
    options = options.parse_args()
    draw = random.Random(options.seed)
    found = list(tables(options.source))
    plain = ask(options.program, found)
    count("as they are", plain)

    drawn = []
    for cells in found:
        cells = [list(cell) for cell in cells]
        for at in amounts(cells):
            first = True
            text = ""
            for sign in cells[at][5]:
                text += draw.choice("123456789" if first else "0123456789") if sign.isdigit() else sign
                first = first and not sign.isdigit()
            cells[at][5] = text
        drawn.append(cells)
    count("random", ask(options.program, drawn))

    planted, wanted = [], []
    for cells, result in zip(found, plain):
        places = amounts(cells)
        if not result or not places:
            continue
        for _ in range(2):
            at = draw.choice(places)
            text = cells[at][5]
            place = draw.choice([i for i, sign in enumerate(text) if sign.isdigit()])
            other = draw.choice([sign for sign in "0123456789" if sign != text[place]])
            changed = [list(cell) for cell in cells]
            changed[at][5] = text[:place] + other + text[place + 1 :]
            cell = [cells[at][0], cells[at][2]]
            planted.append(changed)
            wanted.append((cell, re.sub(r"\D", "", text), cell in result["proved"], len(result.get("broken", []))))
    total = collections.Counter()
    for (cell, digits, proved, before), result in zip(wanted, ask(options.program, planted)):
        result = result or {"proved": []}
        broken = result.get("broken", [])
        total["changed"] += 1
        total["proved before"] += proved
        total["still proved"] += cell in result["proved"]
        total["noticed"] += len(broken) > before
        likely = [b["likely"] for b in broken if b.get("likely")]
        if likely and len(broken) > before:
            total["other reading given"] += 1
            total["and right"] += any(
                r["cell"] == cell and re.sub(r"\D", "", r["value"]).lstrip("0") == digits.lstrip("0")
                for r in likely
            )
    print("one digit: " + ", ".join(f"{name} {number}" for name, number in total.items()))


if __name__ == "__main__":
    main()
