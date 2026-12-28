"""Physical workbook audit including repeated labels. See WORKBOOKS.md.

Apply identical selection on the original cached workbook cells. Never shift
rows, match by amount, skip duplicates or search a second table to earn credit.
Count blanked, rounded and unlocated values against the fixed denominator.
"""

import argparse
import json
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from openpyxl import load_workbook
from record_external import money
from record_external_cached import overlap, projection
from record_workbooks import date, files, reference, visible


def occurrences(book, unit):
    records = {}
    source = load_workbook(book, data_only=True, read_only=True)
    try:
        for page, sheet in enumerate(source, 1):
            dates = {}
            for row, cells in enumerate(sheet.values):
                if not row and (not cells or unit not in visible(cells[0])):
                    break
                for col, x in enumerate(cells[1:], 1):
                    if row < 4 and (d := date(x)):
                        dates[col] = row, d
                    if col in dates and visible(cells[0]) and type(x) in (int, float):
                        at, d = dates[col]
                        records[page, row, col] = (visible(cells[0]), d, at, Decimal(str(x)))
    finally:
        source.close()
    independent = reference(book, unit)
    observed = defaultdict(list)
    for label, when, _, value in records.values():
        observed[label, when].append(value)
    if observed != independent:
        raise ValueError("Selection differs from workbook reference")
    return records, {k for k, v in observed.items() if len(v) > 1}


def mapped(tables, unit):
    counts = Counter(t["page"] for t in tables)
    indexed = {}
    for table in tables:
        page = table["page"]
        if counts[page] != 1:
            continue
        rows = {r["row"]: r for r in table["records"]}
        grid = {(i, c["col"]): visible(c["text"]) for i, r in rows.items() for c in r["cells"]}
        if unit not in grid.get((0, 0), ""):
            continue
        headings = {c["col"]: c["header_cells"] for c in table["columns"]}
        figures = defaultdict(list)
        for i, row in rows.items():
            for fig in row.get("figures", []):
                figures[i, fig["col"]].append(fig)
        indexed[page] = grid, rows, headings, figures
    return indexed


def status(indexed, key, fact):
    page, row, col = key
    label, when, at, value = fact
    if page not in indexed:
        return "no_single_grid_with_unit"
    grid, rows, headings, figures = indexed[page]
    if grid.get((row, 0)) != label or date(grid.get((at, col))) != when:
        return "label_or_date_off_address"
    if rows[row].get("label_col") != 0 or [at, col] not in headings.get(col, []):
        return "unconfirmed_label_or_heading"
    proposals = figures[row, col]
    if len(proposals) != 1:
        return "no_single_figure"
    fig = proposals[0]
    if fig["header"] != [at, col] or fig["parts"] != [col]:
        return "off_anchor"
    amount = Decimal(fig["decimal"])
    if money(grid[row, col]) != amount:
        return "display_disagreement"
    if amount != value:
        return "different_from_cached_cell"
    return "exact"


def audit(folder, earlier, apps):
    inputs = files(earlier)
    raw = folder / "raw"
    events = [json.loads(x) for x in (raw / "librarian-parse.jsonl").read_text().splitlines()]
    if sorted(e["name"] for e in events) != sorted(inputs):
        raise ValueError("Check receipt inventory")
    buckets = defaultdict(lambda: defaultdict(Counter))
    for e in events:
        name = e["name"]
        group, unit, digest = inputs[name]
        path = folder / "input" / (name + ".xlsx")
        data = path.read_bytes()
        layout = raw / (name + ".layout.json")
        receipt = e["result"]
        source, layout_hash = blake3(data).hexdigest(), blake3(layout.read_bytes()).hexdigest()
        if (sha256(data).hexdigest() != digest or e["status"] != "parsed" or receipt.get("note")
                or receipt["attempts"] != 1 or receipt.get("already_parsed")
                or receipt["layout_blake3"] != layout_hash or receipt["source_blake3"] != source):
            raise ValueError("Unclean source or layout")
        records, repeats = occurrences(path, unit)
        sets = []
        for tag, app in apps.items():
            indexed = mapped(projection(app, layout, layout_hash, source), unit)
            exact = set()
            for key, fact in records.items():
                outcome = status(indexed, key, fact)
                if outcome == "exact":
                    exact.add(key)
                for category in (group, "pooled", "repeat" if fact[:2] in repeats else "unique"):
                    buckets[category][tag][outcome] += 1
                    buckets[category][tag]["eligible"] += 1
            sets.append(exact)
        for category in (group, "pooled"):
            bucket = buckets[category]
            bucket["paired"].update(overlap(*sets, len(records)))
            if records:
                gain = len(sets[1]) - len(sets[0])
                bucket["issuers"]["higher" if gain > 0 else "lower" if gain < 0 else "equal"] += 1
    return dict(buckets)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    cli.add_argument("--first", type=Path, required=True)
    cli.add_argument("--second", type=Path, required=True)
    cli.add_argument("--earlier", action="store_true")
    args = cli.parse_args()
    apps = dict(first=args.first, second=args.second)
    pins = {key: sha256(app.read_bytes()).hexdigest() for key, app in apps.items()}
    result = audit(args.work, args.earlier, apps)
    if pins != {key: sha256(app.read_bytes()).hexdigest() for key, app in apps.items()}:
        raise ValueError("Changed executable")
    print(json.dumps(dict(pins=pins, results=result), indent=2))


if __name__ == "__main__":
    main()
