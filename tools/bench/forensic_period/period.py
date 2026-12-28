"""Lock BEA regional year and quarter grids from vintage-specific Excel sheets and PDFs."""

import argparse
import hashlib
import json
import re
import subprocess
from decimal import Decimal
from pathlib import Path

import openpyxl
import pymupdf as pdf
from blake3 import blake3

PANEL = {
    "1q24": ("2024-06", 10),
    "2q24": ("2024-09", 10),
    "3q24": ("2024-12", 10),
    "1q25": ("2025-06", 8),
}
MANIFEST = Path(__file__).with_name("sources.json")


def sha(buf):
    return hashlib.sha256(buf).hexdigest()


def digest(obj):
    return sha(json.dumps(obj, sort_keys=True, separators=(",", ":")).encode())


def check(ok, msg):
    if not ok:
        raise ValueError(msg)


def fold(text):
    s = re.sub("[^a-z0-9]", "", text.casefold())
    s = re.sub(r"(?<=precedingperiod)1|(?<=netearnings)2|(?<=percentchange)1", "", s)
    return re.sub(r"(?<=\d)[pr](?=q|$)", "", s)


def download(work, date, ext):
    name = f"stgdppi{date}.{ext}"
    p = work / name
    if not p.exists():
        data = subprocess.check_output(
            [
                "curl",
                "-qfsSL",
                "--max-time",
                "90",
                "--max-filesize",
                "3500000",
                "--proto",
                "=https",
                f"https://www.bea.gov/sites/default/files/{PANEL[date][0]}/{name}",
            ]
        )
        p.write_bytes(data)
    return p


def headings(table, j):
    def words(*parts):
        return " ".join(str(p).strip() for p in parts if p)

    if j == 3:

        def periods(start, stop):
            out = []
            y = None
            for i in range(start, stop):
                y = table[3][i] or y
                check(y, "Missing year")
                out.append(words(y, table[4][i]))
            return out

        money = next(v for v in table[1][1:8] if v)
        rates = next(v for v in table[1][8:] if v)
        cols = [words(money, table[2][1]), words(money, table[2][2])]
        cols.extend(words(money, table[2][3], t) for t in periods(3, 8))
        cols.extend(words(rates, t) for t in periods(8, 16))
    else:
        cols = [words(table[1][1], table[2][k]) for k in range(1, 5)]
        cols.append(words(table[1][5]))
        cols.extend(words(table[1][6], table[2][6], table[3][k]) for k in range(6, 9))
        cols.extend(words(table[1][9], table[2][k]) for k in range(9, 13))
    check(len(set(map(fold, cols))) == len(cols), "Duplicate headings")
    return cols


def verify(page, table, j, file):
    cols = headings(table, j)
    width = len(cols)
    src = table[5:65] if j == 3 else table[4:64]
    check(src[0][0].strip() == "United States" and src[-1][0].strip() == "Washington", "Extent")
    words = sorted(page.get_text("words"), key=lambda w: (round(w[1]), w[0]))
    start = next(w[1] for w in words if w[4] == "United")
    points = [
        w for w in words if w[1] > start - 3 and re.fullmatch(r"-?[0-9,]+(?:\.\d+)?|\.{4,}", w[4])
    ]
    check(len(points) >= len(src) * width, f"Short page {len(points)} {width}")
    poppler = subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
    strings = [" ".join(t.split()) for t in poppler.splitlines()]
    rows, boxes = [], []
    for i, entry in enumerate(src):
        name = entry[0].strip()
        cells = sorted(points[i * width : (i + 1) * width], key=lambda w: w[0])
        vals = []
        coords = []
        for k, (w, value) in enumerate(zip(cells, entry[1 : width + 1], strict=True)):
            check(
                abs(cells[0][1] - w[1]) < 3 and abs(w[2] - points[k][2]) < 24,
                f"Alignment {i} {k} {w}",
            )
            if value == "........":
                check(w[4] == value, "Missing rank")
                vals.append(None)
                coords.append(None)
                continue
            check(
                Decimal(str(value)) == Decimal(w[4].replace(",", "")),
                f"Amount {i + 1} {k} {value} {w[4]}",
            )
            vals.append(w[4])
            coords.append([round(x, 2) for x in w[:4]])
        check(" ".join([name] + [w[4] for w in cells]) in strings, f"Poppler mismatch {name}")
        rows.append([name, vals])
        boxes.append(coords)
    check(len(set(fold(s) for s, _ in rows)) == 60, "Row collision")
    return cols, rows, boxes


def build(work):
    work.mkdir(parents=True, exist_ok=True)
    out = work / "pdfs"
    out.mkdir(exist_ok=True)
    key = {}
    sources = {}
    for date, (_, number) in PANEL.items():
        src = download(work, date, "pdf")
        companion = download(work, date, "xlsx")
        book = openpyxl.load_workbook(companion, data_only=True, read_only=True)
        doc = pdf.open(src)
        entry = sources[date] = dict(
            pdf=sha(src.read_bytes()), workbook=sha(companion.read_bytes())
        )
        for j in (3, 4):
            page = doc[number - 1 + j - 3]
            tab = list(book[f"Table {j}"].iter_rows(values_only=True))
            check(
                "Personal Income" in tab[0][0] and f"Table {j}." in page.get_text(),
                "Wrong schedule",
            )
            stem = f"w{len(key):03d}"
            single = pdf.open()
            single.insert_pdf(doc, from_page=page.number, to_page=page.number)
            data = single.tobytes(garbage=4, deflate=True, no_new_id=True)
            file = out / (stem + ".pdf")
            file.write_bytes(data)
            check(
                pdf.open(file)[0].get_pixmap().samples == page.get_pixmap().samples,
                "Changed rendering",
            )
            cols, rows, boxes = verify(page, tab, j, file)
            kind = "periods" if j == 3 else "components"
            entry[kind] = dict(page=page.number + 1, table=j)
            key[stem] = dict(
                date=date,
                family=kind,
                physical_page=page.number + 1,
                columns=cols,
                rows=rows,
                boxes=boxes,
                source_blake3=blake3(data).hexdigest(),
            )
    return key, dict(sources=sources, answers=digest(key))


def main():
    cli = argparse.ArgumentParser()
    cli.add_argument("work", type=Path)
    work = cli.parse_args().work
    key, manifest = build(work)
    check(manifest == json.loads(MANIFEST.read_text()), "Source or answer hash mismatch")
    (work / "truth.json").write_text(json.dumps(key, sort_keys=True))
    print(manifest["answers"])


if __name__ == "__main__":
    main()
