"""Compare two readings of the same pages by their records, without the answers.

    for f in LEFT/*.layout.json; do librarian records "$f" > "${f%.layout.json}.records.json"; done
    python3 tools/bench/record_choice.py compare LEFT RIGHT
    python3 tools/bench/record_choice.py damage LEFT
    python3 tools/bench/record_choice.py score LEFT RIGHT TRUTH.json

LEFT and RIGHT are folders with one NAME.records.json for each document, made by two programs from the
same files. Only the standard library is needed.

compare  counts signs on each page and says which reading has more of each. `--pages` lists the pages.
damage   puts one known error into a table of each page and counts how often each sign prefers the
         undamaged reading. It shows what the signs cannot see.
score    needs annotations: {NAME: [{"page": 1, "words": [..], "value": "-12.50", "label": [..],
         "heading": [..], "section": [..]}]}. The numbers are the word numbers of the layout file.
         It says how often each sign picks the reading with more amounts fully right. Name words
         without a letter or digit, such as leader dots, in "marks"; they are not compared.
         The layouts must come from `librarian parse --words`.

The signs reward a complete reading. They do not show that a reading is right, and a false table
that is full of numbers raises them. See "Which reading to trust without the answers" in
review/frontier/README.md.
"""

import argparse
import collections
import copy
import json
import math
import random
import sys
from decimal import Decimal
from pathlib import Path

# An address is the section, the row label and the heading path of an amount.
SIGNS = {
    "addresses": "amounts with an address that occurs once",
    "read": "amounts read",
    "sums": "amounts that are the sum of those above them",
    "addresses, no years": "the first, without amounts printed as a year",
}
ORDER = ("addresses", "sums", "read")


def readings(folder):
    """The tables of each page: {(name, page): [table, ..]}. The page None marks a document."""
    out, files = {}, sorted(Path(folder).glob("*.records.json"))
    if not files:
        sys.exit(f"{folder}: no *.records.json")
    for file in files:
        name = file.name.removesuffix(".records.json")
        try:
            report = json.loads(file.read_text(encoding="utf-8"))
        except ValueError:
            sys.exit(f"{file}: not a records report")
        out[name, None] = []
        for table in report["tables"]:
            out.setdefault((name, table["page"]), []).append(table)
    return out


def addition(stack, value):
    """How many amounts directly above add up to this one, or give it when the later ones are taken off."""
    if abs(value) < 100:
        return 0
    for count in range(2, min(len(stack), 40) + 1):
        last = stack[-count:]
        if value in (sum(last), 2 * last[0] - sum(last)):
            return count
    return 0


def signs(tables):
    found = collections.Counter()
    for table in tables:
        text = {
            (c["row"], c["col"]): c["text"].strip() for r in table["records"] for c in r["cells"]
        }
        heading = [tuple(p for p in c["path"] if p.strip()) for c in table["columns"]]
        every, dated, columns = (
            collections.Counter(),
            collections.Counter(),
            collections.defaultdict(list),
        )
        for record in table["records"]:
            label = (
                ""
                if record["label_col"] is None
                else text.get((record["row"], record["label_col"]), "")
            )
            section = tuple(
                " ".join(v for (r, _), v in sorted(text.items()) if r == row and v)
                for row in record["section_rows"]
            )
            for figure in record["figures"]:
                value, printed = (
                    Decimal(figure["decimal"]),
                    text.get((record["row"], figure["col"]), ""),
                )
                found["read"] += 1
                columns[figure["col"]].append(value)
                if label and heading[figure["col"]]:
                    address = section, label, heading[figure["col"]]
                    every[address] += 1
                    year = (
                        1900 <= value <= 2100
                        and "," not in printed
                        and sum(c.isdigit() for c in printed) == 4
                    )
                    dated[address] += not year
        found["addresses"] += sum(n == 1 for n in every.values())
        found["addresses, no years"] += sum(n == 1 for n in dated.values())
        for column in columns.values():
            stack = []
            for value in column:
                if count := addition(stack, value):
                    del stack[-count:]
                    found["sums"] += 1
                stack.append(value)
    return found


def choice(left, right, order):
    """-1 for the left reading, 1 for the right one, 0 when the signs do not tell them apart."""
    return next(
        ((right[s] > left[s]) - (right[s] < left[s]) for s in order if left[s] != right[s]), 0
    )


def chance(a, b):
    """The probability of a split at least this uneven if both sides were equally likely."""
    n = a + b
    return min(1.0, 2 * sum(math.comb(n, k) for k in range(min(a, b) + 1)) / 2**n) if n else 1.0


def compare(args):
    left, right = readings(args.left), readings(args.right)
    names = {n for n, _ in left} & {n for n, _ in right}
    if missing := len({n for n, _ in left} ^ {n for n, _ in right}):
        print(f"{missing} documents are in one folder only and are left out")
    keys = sorted(k for k in left.keys() | right.keys() if k[0] in names and k[1] is not None)
    rows = [(k, signs(left.get(k, [])), signs(right.get(k, []))) for k in keys]
    print(f"pages with a table in either reading: {len(rows)}")
    print(f"{'sign':46} {'left':>9} {'right':>9}   pages with more: left, right   chance")
    for sign, meaning in SIGNS.items():
        picks = [choice(a, b, (sign,)) for _, a, b in rows]
        more = picks.count(-1), picks.count(1)
        total = sum(a[sign] for _, a, _ in rows), sum(b[sign] for _, _, b in rows)
        print(
            f"{meaning:46} {total[0]:9} {total[1]:9}   {more[0]:21} {more[1]:6}   {chance(*more):.3g}"
        )
    if args.pages:
        for (name, page), a, b in rows:
            if side := choice(a, b, ORDER):
                counts = ", ".join(f"{s} {a[s]}/{b[s]}" for s in ORDER)
                print(f"{'left ' if side < 0 else 'right'}  {name} page {page}: {counts}")


def figures(table):
    return [(r, f) for r in table["records"] for f in r["figures"]]


def wrong_digit(table, rng):
    choices = [f for _, f in figures(table) if len(f["decimal"].strip("-")) > 4]
    if not choices:
        return False
    figure = rng.choice(choices)
    digits = list(figure["decimal"])
    at = rng.choice([i for i, c in enumerate(digits) if c.isdigit()][:-2])
    digits[at] = str((int(digits[at]) + rng.randint(1, 9)) % 10)
    figure["decimal"] = "".join(digits)
    return True


def wrong_sign(table, rng):
    figure = rng.choice([f for _, f in figures(table) if Decimal(f["decimal"])] or [None])
    if figure:
        figure["decimal"] = (
            figure["decimal"][1:] if figure["decimal"][0] == "-" else "-" + figure["decimal"]
        )
    return figure is not None


def missing_row(table, rng):
    rng.choice([r for r in table["records"] if r["figures"]])["figures"] = []
    return True


def next_column(table, rng):
    last = len(table["columns"]) - 1
    free = [
        f
        for r, f in figures(table)
        if f["col"] < last and all(g["col"] != f["col"] + 1 for g in r["figures"])
    ]
    if free:
        rng.choice(free)["col"] += 1
    return bool(free)


def swapped_amounts(table, rng):
    rows = [r["figures"] for r in table["records"] if len(r["figures"]) > 1]
    rows = [f for f in rows if f[0]["decimal"] != f[1]["decimal"]]
    if rows:
        a, b = rng.choice(rows)[:2]
        a["col"], b["col"] = b["col"], a["col"]
    return bool(rows)


def swapped_headings(table, rng):
    used, columns = sorted({f["col"] for _, f in figures(table)}), table["columns"]
    near = [
        (a, b)
        for a, b in zip(used, used[1:], strict=False)
        if columns[a]["path"] != columns[b]["path"]
    ]
    if near:
        a, b = rng.choice(near)
        columns[a]["path"], columns[b]["path"] = columns[b]["path"], columns[a]["path"]
    return bool(near)


def years_as_amounts(table, rng):
    row = max(r["row"] for r in table["records"]) + 1
    used = sorted({f["col"] for _, f in figures(table)} - {0})
    cells = [{"row": row, "col": c, "text": str(2010 - i)} for i, c in enumerate(used)]
    record = {
        "row": row,
        "label_col": 0,
        "section_rows": [],
        "cells": [{"row": row, "col": 0, "text": "Year ended"}, *cells],
        "figures": [{"col": c["col"], "decimal": c["text"]} for c in cells],
    }
    table["records"].insert(0, record)
    return bool(cells)


ERRORS = {
    "one digit wrong": wrong_digit,
    "sign lost or added": wrong_sign,
    "amounts of a row missing": missing_row,
    "amount in the next column": next_column,
    "two amounts of a row swapped": swapped_amounts,
    "two headings swapped": swapped_headings,
    "a row of years taken for amounts": years_as_amounts,
}


def damage(args):
    pages, rng = readings(args.left), random.Random(args.seed)  # noqa: S311
    print(
        "How often a sign prefers the undamaged reading / the damaged one, in percent of the pages"
    )
    print(f"{'error':34} {'pages':>5}  " + "  ".join(f"{s:>19}" for s in SIGNS))
    for name, apply in ERRORS.items():
        count, got = 0, collections.Counter()
        for tables in pages.values():
            changed = copy.deepcopy(tables)
            large = [t for t in changed if len(figures(t)) >= 8]
            if not large or not apply(rng.choice(large), rng):
                continue
            count += 1
            before, after = signs(tables), signs(changed)
            for sign in SIGNS:
                got[sign, choice(before, after, (sign,))] += 1
        part = 100 / max(1, count)
        print(
            f"{name:34} {count:5}  "
            + "  ".join(f"{part * got[s, -1]:13.0f} /{part * got[s, 1]:4.0f}" for s in SIGNS)
        )


def fully_right(tables, items):
    """The amounts whose value, label, heading and section all agree with the annotation."""
    at = {}
    for table in tables:
        cells = {
            (c["row"], c["col"]): set(c.get("words", ()))
            for r in table["records"]
            for c in r["cells"]
        }
        rows = collections.defaultdict(set)
        for (row, _), words in cells.items():
            rows[row] |= words
        heads = [
            set().union(*(cells.get(tuple(c), ()) for c in h["header_cells"]))
            for h in table["columns"]
        ]
        for record in table["records"]:
            label = (
                set()
                if record["label_col"] is None
                else cells.get((record["row"], record["label_col"]), set())
            )
            section = set().union(*(rows[r] for r in record["section_rows"]))
            for figure in record["figures"]:
                for part in figure["parts"]:
                    for word in cells.get((record["row"], part), ()):
                        at[word] = Decimal(figure["decimal"]), label, heads[figure["col"]], section
    right = 0
    for item in items:
        marks = set(item.get("marks", ()))
        want = [set(item[k]) - marks for k in ("label", "heading", "section")]
        reading = next((at[w] for w in item["words"] if w in at), None)
        right += bool(
            reading
            and reading[0] == Decimal(item["value"])
            and [s - marks for s in reading[1:]] == want
        )
    return right


def score(args):
    truth, items = (
        json.loads(Path(args.truth).read_text(encoding="utf-8")),
        collections.defaultdict(list),
    )
    for name, amounts in truth.items():
        for amount in amounts:
            items[name, amount["page"]].append(amount)
    left, right, rows = readings(args.left), readings(args.right), []
    for key, amounts in sorted(items.items()):
        a, b = left.get(key, []), right.get(key, [])
        rows.append((fully_right(a, amounts), fully_right(b, amounts), signs(a), signs(b)))
    total = [sum(r[0] for r in rows), sum(r[1] for r in rows)]
    # Without --better the reader that is better on average is taken from these very pages.
    better = {"left": -1, "right": 1}.get(args.better) or (1 if total[1] > total[0] else -1)
    differ = [r for r in rows if r[0] != r[1]]
    wanted = [1 if r[1] > r[0] else -1 for r in differ]
    print(
        f"annotated amounts {sum(map(len, items.values()))}, fully right: left {total[0]}, right {total[1]}"
    )
    print(f"pages {len(rows)}, of them with a difference {len(differ)}; pages chosen rightly:")
    print(f"{'always the ' + ('right' if better > 0 else 'left'):34} {wanted.count(better):4}")
    for name, order in [*((s, (s,)) for s in SIGNS), (", then ".join(ORDER), ORDER)]:
        final = [choice(r[2], r[3], order) or better for r in differ]
        rightly = sum(f == w for f, w in zip(final, wanted, strict=False))
        gained = sum(f == w != better for f, w in zip(final, wanted, strict=False))
        lost = wanted.count(better) - (rightly - gained)
        amounts = sum(r[(choice(r[2], r[3], order) or better) > 0] for r in rows)
        print(
            f"{name:34} {rightly:4}, gained {gained}, lost {lost}, chance {chance(gained, lost):.3g}; amounts {amounts}"
        )


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    commands = parser.add_subparsers(required=True)
    command = commands.add_parser("compare")
    command.add_argument("left")
    command.add_argument("right")
    command.add_argument(
        "--pages", action="store_true", help="list the pages that the signs tell apart"
    )
    command.set_defaults(run=compare)
    command = commands.add_parser("damage")
    command.add_argument("left")
    command.add_argument("--seed", type=int, default=3)
    command.set_defaults(run=damage)
    command = commands.add_parser("score")
    command.add_argument("left")
    command.add_argument("right")
    command.add_argument("truth")
    command.add_argument(
        "--better",
        choices=("left", "right"),
        help="the better reader on average, known from other pages",
    )
    command.set_defaults(run=score)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
