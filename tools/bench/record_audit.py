"""Verify records against an isolated, completed parse. Emit aggregate counts only.

Run with Python 3.12 and blake3. See review/records/DP.md for the pinned DP run.
Conservation of the original parser's cells says nothing about their accuracy.
"""

import argparse
import json
import re
import subprocess
import tempfile
from collections import Counter
from decimal import Decimal, InvalidOperation
from pathlib import Path

import benchmark
from blake3 import blake3

DP_PDFS = "2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e"


def require(condition):
    if not condition:
        raise ValueError("record conservation check failed")


def unique(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs))
    return obj


def verify_figures(record, originals, columns, stats):
    # Each derived amount must be supported by original anchors in this row.
    used = set()
    for figure in record["figures"]:
        pieces = []
        digits = []
        for col in figure["parts"]:
            require(col not in used)
            used.add(col)
            source = originals[record["row"], col]
            require(figure["header"] == columns[col]["header_cells"][-1])
            require(columns[col]["header_cells"] == columns[figure["col"]]["header_cells"])
            pieces.append(source["text"].strip())
            if re.search("[0-9]", pieces[-1]):
                digits.append(col)
        require(digits == [figure["col"]])
        text = "".join(pieces).replace("−", "-").replace(",", "")
        if figure["symbol"]:
            require(text.count(figure["symbol"]) == 1)
            text = text.replace(figure["symbol"], "")
        text = "".join(text.split())
        if text.startswith("(") and text.endswith(")"):
            text = "-" + text[1:-1]
        require(Decimal(text) == Decimal(figure["decimal"]))
        stats["figure_parts"] += len(pieces)
        stats["figures"] += 1


def verify_totals(table):
    for check in table["checks"]:
        terms = table["records"][check["first_row"] : check["total_row"] + 1]
        require(len(terms) >= 3 and terms[-1]["row"] == check["total_row"])
        sums = [0] * len(check["headers"])
        columns = table["columns"]
        paths = [columns[f["col"]]["header_cells"] for f in terms[-1]["figures"]]
        for record in terms:
            require([f["header"] for f in record["figures"]] == check["headers"])
            require([columns[f["col"]]["header_cells"] for f in record["figures"]] == paths)
            sign = -1 if record["row"] == check["total_row"] else 1
            for i, figure in enumerate(record["figures"]):
                sums[i] += sign * int(Decimal(figure["decimal"]) * 100)
        require([str(n) for n in sums] == check["residuals"])


def compare(layout, result, stats):
    require(result["schema"] == "librarian-records-v1")
    require(result["source_blake3"] == layout["source_blake3"])
    require(result["pages"] == layout["document"]["pages"])
    elements = [e for e in layout["document"]["elements"] if e["role"] == "table" or e.get("cells")]
    tables = result["tables"]
    require(len(tables) == len(elements) == len({e["id"] for e in elements}))
    count = 0
    for element, table in zip(elements, tables, strict=True):
        require(table["element"] == element["id"])
        for key in ("page", "origin", "rows", "cols"):
            require(table[key] == element.get(key, 0))
        records, columns = table["records"], table["columns"]
        require(len(records) == table["rows"] and len(columns) == table["cols"])
        cells = element.get("cells", [])
        originals = {(cell["row"], cell["col"]): cell for cell in cells}
        require(len(originals) == len(cells))
        seen = set()
        captions = set(table.get("caption_rows", []))
        require(len(captions) == len(table.get("caption_rows", [])))
        require(bool(captions) == ("inferred_caption" in table["review"]))
        for row in captions:
            require(0 <= row < table["header_rows"] and records[row]["role"] == "header")
            occupied = [c for c in records[row]["cells"] if c["text"].strip()]
            require(len(occupied) == 1 and occupied[0]["col"] == 0)
            stats["caption_rows"] += 1
        for row, record in enumerate(records):
            require(record["row"] == row)
            if record["label_col"] is not None:
                require(originals[row, record["label_col"]]["text"].strip())
                stats["label_links"] += 1
            for parent in record["section_rows"]:
                require(0 <= parent < row and records[parent]["role"] == "section")
                stats["section_links"] += 1
            verify_figures(record, originals, columns, stats)
            for cell in record["cells"]:
                addr = row, cell["col"]
                require(addr not in seen and originals[addr] == cell)
                seen.add(addr)
        require(seen == originals.keys())
        for col, column in enumerate(columns):
            require(column["col"] == col)
            inferred = []
            for text, addr in zip(column["path"], column["header_cells"], strict=True):
                cell = originals[tuple(addr)]
                require(text == cell["text"].strip())
                require(cell["row"] < table["header_rows"] and cell["row"] not in captions)
                if not cell["col"] <= col < cell["col"] + cell.get("colspan", 1):
                    require("inferred_group" in table["review"])
                    inferred.append(addr)
                stats["header_links"] += 1
            require(inferred == column["inferred_cells"])
            stats["inferred_links"] += len(inferred)
        verify_totals(table)
        count += len(cells)
        stats["word_links"] += sum(len(c.get("words", [])) for c in cells)
        stats["records"] += len(records)
        stats["tables_flagged"] += bool(table["review"])
        stats["arithmetic_checks"] += len(table["checks"])
    require(count == result["cells"])
    stats["tables"] += len(tables)
    stats["with_tables"] += bool(tables)
    stats["cells"] += count
    stats["verified"] += 1


def audit(path, receipt, args, library):
    data = path.read_bytes()
    digest = receipt["layout_blake3"]
    require(blake3(data).hexdigest() == digest)
    layout = json.loads(data, object_pairs_hook=unique)
    require(layout["source_blake3"] == receipt["source_blake3"])
    command = [args.librarian, "--library", library, "records", path, "--expect-layout", digest]
    run = subprocess.run(command, capture_output=True, timeout=60)
    require(blake3(path.read_bytes()).hexdigest() == digest)
    if run.returncode:
        return Counter(command_failed=1)
    stats = Counter()
    result = json.loads(run.stdout, object_pairs_hook=unique)
    require(result["layout_blake3"] == digest)
    compare(layout, result, stats)
    return stats


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--librarian", type=Path, required=True)
    parser.add_argument("--dp", type=Path, help="Pinned DP-Bench PDFs, enables odd/even aggregates")
    parser.add_argument("folder", type=Path, help="The parse output directory")
    args = parser.parse_args()
    args.librarian = args.librarian.resolve(strict=True)
    binary = benchmark.digest(args.librarian)
    lines = (args.folder / "librarian-parse.jsonl").read_bytes().splitlines()
    rows = [json.loads(line, object_pairs_hook=unique) for line in lines]
    require(rows and all(r["status"] == "parsed" and not r["result"].get("note") for r in rows))
    receipts = {r["name"]: r["result"] for r in rows}
    files = sorted(args.folder.glob("*.layout.json"))
    require(len(files) == len(rows) == len(receipts))
    require({p.name for p in files} == {name + ".layout.json" for name in receipts})
    if args.dp:
        pdfs = benchmark.guard.pdfs(args.dp)
        require(benchmark.fingerprint(pdfs) == DP_PDFS and len(pdfs) == 200)
        require({p.stem for p in pdfs} == receipts.keys())
        for pdf in pdfs:
            require(blake3(pdf.read_bytes()).hexdigest() == receipts[pdf.stem]["source_blake3"])

    totals = {"all": Counter()}
    with tempfile.TemporaryDirectory() as library:
        for path in files:
            name = path.name.removesuffix(".layout.json")
            try:
                stats = audit(path, receipts[name], args, library)
            except (
                ValueError,
                TypeError,
                KeyError,
                IndexError,
                InvalidOperation,
                OSError,
                subprocess.TimeoutExpired,
            ):
                stats = Counter(audit_failed=1)
            stats["attempted"] = 1
            totals["all"].update(stats)
            if args.dp:
                split = "development" if int(name) % 2 else "holdout"
                totals.setdefault(split, Counter()).update(stats)
    require(benchmark.digest(args.librarian) == binary)
    print(json.dumps({"binary_sha256": binary, "counts": totals}, indent=2))
    if totals["all"]["verified"] != len(files):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
