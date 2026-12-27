"""Private external sparse-ledger check on two pinned public publications.

Python 3.12, PyMuPDF 1.26.6 for whole-page copying, curl. Raw PDFs stay private.
The companion ledger_keys.txt contains SHA-256 prefixes of normalized labels
plus manually transcribed debit/credit facts. Each entry is one row with the two
amounts separated by a slash. Empty sides and parenthesized signs are significant.
Scoring requires one row per named account in a three-column table and exact
numeric agreement on both sides. Printed totals and untargeted tables are outside
this diagnostic. Report all three groups separately. See PUBLIC_LEDGERS.md.
"""
import argparse
from collections import Counter, defaultdict
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
import unicodedata

SOURCES = {
    "nios": ("https://cdn.nios.ac.in/cms/documents/2020/Jun/29/320EL10.pdf",
             "3d0f5bae1b387fdaeb99dd97b0451008020e1b362fd50dbde98586de7791378f",
             [8, 16, 18, 20]),
    "sss": ("https://www.sss.gov.ph/wp-content/uploads/2024/11/"
            "3rd-Qtr-2024-Financial-Statement-and-Trial-Balance.pdf",
            "4f54937e678a861f0c127d1da79680b619f3011b02e49e2c58ae1931669945df", [5, 6]),
}
KEYS = "695a1e674a6dd75313ad4dd8699e9f75f958e7eef2c99f4c0f50d4d1326a03ac"
GROUP = {"nios08": "ruled", "nios18": "ruled", "nios20": "ruled", "nios16": "blank_row",
         "sss05": "borderless", "sss06": "borderless"}


def normalized_label(text):
    raw = unicodedata.normalize("NFKC", text).casefold()
    return sha256("".join(c for c in raw if c.isalnum()).encode()).hexdigest()[:20]


def numeric(text):
    # Allow western thousands commas only in valid groups.
    value = unicodedata.normalize("NFKC", text).strip()
    if re.fullmatch(r"(?:\d{1,3}(?:,\d{3})+|\(\d{1,3}(?:,\d{3})+\))", value):
        return value.replace(",", "")
    return value


def labels(path):
    raw = path.read_bytes()
    if sha256(raw).hexdigest() != KEYS:
        raise ValueError("Unexpected label key file")
    result = defaultdict(dict)
    for line in raw.decode().splitlines():
        if line.startswith("["):
            page = line[1:-1]
        else:
            key, amounts = line.split()
            if key in result[page]:
                raise ValueError("Duplicate row label")
            result[page][key] = tuple(amounts.split("/"))
    for pages, total in [(("nios08",), 211500), (("nios16",), 100000), (("nios18",), 203400),
                         (("nios20",), 157300), (("sss05", "sss06"), 1321032357249)]:
        for side in (0, 1):
            values = (pair[side] for name in pages for pair in result[name].values())
            if sum(int(s.replace("(", "-").replace(")", "") or 0) for s in values) != total:
                raise ValueError("Transcription differs from printed control total")
    return result


def prepare(dest, cache):
    import pymupdf as fitz
    os.umask(0o077)
    dest.mkdir(parents=True, exist_ok=False)
    cache.mkdir(parents=True, exist_ok=True)
    for source, (url, digest, pages) in SOURCES.items():
        path = cache / f"{source}.pdf"
        if not path.exists():
            subprocess.run(["curl", "--retry", "2", "--max-time", "60", "-fsSL", url,
                            "-o", str(path)], check=True)
        if sha256(path.read_bytes()).hexdigest() != digest:
            raise ValueError("Unexpected source PDF")
        with fitz.open(path) as original:
            for page in pages:
                with fitz.open() as out:
                    out.insert_pdf(original, from_page=page-1, to_page=page-1)
                    out.save(dest / f"{source}{page:02d}.pdf", no_new_id=True)
    print(json.dumps({"pages": len(GROUP), "labels_sha256": KEYS}))


def recognized(layout):
    values = defaultdict(list)
    for table in layout["document"]["elements"]:
        if table.get("cols") != 3 or not table.get("cells"):
            continue
        rows = defaultdict(dict)
        for cell in table["cells"]:
            row, col = cell["row"], cell["col"]
            if col in rows[row]:
                raise ValueError("Duplicate anchor")
            if cell.get("rowspan", 1) == cell.get("colspan", 1) == 1:
                rows[row][col] = cell["text"]
        for row in rows.values():
            if set(row) == {0, 1, 2}:
                values[normalized_label(row[0])].append((numeric(row[1]), numeric(row[2])))
    return values


def report(root, records):
    if {p.name.removesuffix(".layout.json") for p in root.glob("*.layout.json")} != set(records):
        raise ValueError("Unexpected layout set")
    status = [json.loads(line) for line in (root / "librarian-parse.jsonl").read_text().splitlines()]
    if len(status) != len(records) or {r["name"] for r in status} != set(records):
        raise ValueError("Incomplete run")
    if any(r["status"] != "parsed" or r["result"].get("note") or r["result"]["attempts"] != 1
           or r["result"].get("already_parsed") for r in status):
        raise ValueError("Run contained a failure, retry or reused page")
    out = defaultdict(Counter)
    for page, expected in records.items():
        layout = json.loads((root / f"{page}.layout.json").read_bytes())
        found = recognized(layout)
        group = out[GROUP[page]]
        group["pages"] += 1
        for key, gold in expected.items():
            copies = found[key]
            pair = copies[0] if len(copies) == 1 else None
            group["named_rows"] += 1
            group["unique_label_in_three_cells"] += int(pair is not None)
            group["exact_row"] += int(gold == pair)
            for i, x in enumerate(gold):
                if x:
                    group["amounts"] += 1
                    group["exact_amount_on_named_side"] += int(pair is not None and pair[i] == x)
                    group["same_amount_on_wrong_side_only"] += int(
                        pair is not None and pair[i] != x and pair[1-i] == x)
    return {"groups": out, "labels_sha256": KEYS}


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    action = ap.add_mutually_exclusive_group(required=True)
    action.add_argument("--prepare", type=Path)
    action.add_argument("--score", type=Path)
    ap.add_argument("--cache", type=Path, default=Path("source"))
    ap.add_argument("--keys", type=Path, default=Path("ledger_keys.txt"))
    args = ap.parse_args()
    if args.prepare:
        prepare(args.prepare, args.cache)
    else:
        print(json.dumps(report(args.score, labels(args.keys)), indent=2))
