"""Post hoc cross-format tests of the date-shaped header heuristic.

Use fresh private directories and local binaries. Office package timestamps may
vary. All formats share the same design. Malformed dates and aliasing are probes.
"""

import argparse
import json
import subprocess
from collections import Counter
from datetime import datetime
from decimal import Decimal
from hashlib import sha256
from html import escape
from pathlib import Path

from blake3 import blake3
from docx import Document
from openpyxl import Workbook
from pptx import Presentation
from pptx.util import Inches
from record_external_cached import projection
from record_workbooks import date

TITLE = "Participation ($ in thousands)"
DURATION = "12 months ended"
DATES = ("Dec. 31, 2024", "Dec. 31, 2023")
CUES = {
    "dated": DATES,
    "reversed": DATES[::-1],
    "impossible": ("Feb. 31, 2024", "Feb. 30, 2023"),
    "same_day": ("Dec. 31, 2024", "Dec 31, 2024"),
    "identical": (DATES[0], DATES[0]),
    "years_as_cash": DATES,
    "iso": ("2024-12-31", "2023-12-31"),
    "bare": ("2024", "2023"),
    "phase": ("Phase 1 2024", "Phase 2 2023"),
    "datetime": (datetime(2024, 12, 31), datetime(2023, 12, 31)),
}


def grid(case):
    values = [110, 120, 130, 140]
    if case == "years_as_cash":
        values = [1930, 1910, 2010, 1980]
    if case == "reversed":
        values = [120, 110, 140, 130]
    return [[TITLE, DURATION, None], [None, *CUES[case]],
            ["Fees", *values[:2]], ["Costs", *values[2:]]]


def create(path, rows, kind):
    if kind == "html":
        body = '<table><tr><td rowspan="2">' + TITLE + '</td><td colspan="2">' + DURATION + "</td></tr>"
        for row in rows[1:]:
            body += "<tr>" + "".join(f"<td>{escape(str(v))}</td>" for v in row if v is not None) + "</tr>"
        path.write_text(body + "</table>")
        return
    if kind == "xlsx":
        book = Workbook()
        sheet = book.active
        for row in rows:
            sheet.append(row)
        sheet.merge_cells("A1:A2")
        sheet.merge_cells("B1:C1")
        for cell in sheet[2][1:]:
            if isinstance(cell.value, datetime):
                cell.number_format = "yyyy-mm-dd"
        book.save(path)
        return
    if kind == "docx":
        book = Document()
        table = book.add_table(rows=4, cols=3)
    else:
        book = Presentation()
        slide = book.slides.add_slide(book.slide_layouts[6])
        table = slide.shapes.add_table(4, 3, Inches(1), Inches(1), Inches(8), Inches(3)).table
    table.cell(0, 0).merge(table.cell(1, 0))
    table.cell(0, 1).merge(table.cell(0, 2))
    for i, row in enumerate(rows):
        for j, val in enumerate(row):
            if val is not None:
                table.cell(i, j).text = str(val)
    book.save(path)


def check(tables, case):
    counts = Counter(tables=len(tables), emitted=0, supported=0, wrong=0)
    if len(tables) != 1:
        return counts
    t = tables[0]
    counts["header_depth"] = t["header_rows"]
    wanted = grid(case)
    seen = Counter()
    for row in t["records"]:
        for f in row.get("figures", []):
            counts["emitted"] += 1
            i, j = row["row"], f["col"]
            if i not in (2, 3) or j not in (1, 2):
                counts["wrong"] += 1
                continue
            seen[i, j] += 1
            counts["wrong"] += Decimal(f["decimal"]) != wanted[i][j]
            name = next((c["text"] for c in row["cells"] if c["col"] == 0), "")
            col = t["columns"][j]
            day = wanted[1][j]
            if isinstance(day, datetime):
                day = day.date().isoformat()
            counts["supported"] += (
                Decimal(f["decimal"]) == wanted[i][j] and seen[i, j] == 1
                and name == wanted[i][0] and row.get("label_col") == 0
                and col["path"] == [DURATION, day] and col["header_cells"] == [[0, 1], [1, j]]
                and f["header"] == [1, j] and f["parts"] == [j]
            )
    counts["duplicated"] = sum(n - 1 for n in seen.values())
    return counts


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    for arg in ["first", "second", "pdfium"]:
        cli.add_argument("--" + arg, type=Path, required=True)
    args = cli.parse_args()
    folder = args.work / "input"
    raw = args.work / "parsed"
    folder.mkdir(parents=True)
    cases = {}
    binaries = {"first": args.first, "second": args.second}
    pins = {k: sha256(v.read_bytes()).hexdigest() for k, v in binaries.items()}
    for case in CUES:
        for kind in (["xlsx"] if case == "datetime" else ["xlsx", "html", "docx", "pptx"]):
            key = kind + "-" + case
            path = folder / (key + "." + kind)
            create(path, grid(case), kind)
            cases[key] = case, path
    subprocess.run([args.second, "--library", args.work / "private", "parse", folder,
                    "--pdfium", args.pdfium, "--create-output", "-o", raw, "--words",
                    "--furniture", "--jobs", "1", "--json"], check=True, capture_output=True, timeout=60)
    results = {}
    for line in (raw / "librarian-parse.jsonl").read_text().splitlines():
        event = json.loads(line)
        name = event["name"]
        case, path = cases.pop(name)
        layout = raw / (name + ".layout.json")
        source = blake3(path.read_bytes()).hexdigest()
        r = event["result"]
        if (event["status"] != "parsed" or r.get("already_parsed") or r.get("note") or r["attempts"] != 1
                or r["source_blake3"] != source or blake3(layout.read_bytes()).hexdigest() != r["layout_blake3"]):
            raise ValueError("Invalid parse")
        results[name] = {tag: check(projection(app, layout, r["layout_blake3"], source), case)
                         for tag, app in binaries.items()}
        results[name]["date_selector_hits"] = sum(date(v) is not None for v in CUES[case])
    if cases or pins != {k: sha256(v.read_bytes()).hexdigest() for k, v in binaries.items()}:
        raise ValueError("Unpaired observations")
    print(json.dumps(dict(pins=pins, results=results), sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
