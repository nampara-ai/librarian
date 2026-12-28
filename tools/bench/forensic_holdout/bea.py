"""Pin BEA monthly publications and compare printed figures to the parallel workbooks."""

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

PANEL = ["0222", "0223", "1023", "0224", "1024", "0225"]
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
    s = s.removeprefix("seasonallyadjustedatannualrates")
    return (
        re.sub("[rp]$", "", s)
        if re.search(r"(?:jan|feb|mar|march|april|may|june|july|aug|sept|oct|nov|dec)[rp]$", s)
        else s
    )


def label(text):
    s = re.sub("[^a-z0-9]", "", text.casefold())
    return re.sub("[1-9]$", "", s)


def download(work, date, ext):
    name = f"pi{date}.{ext}"
    month = "03" if date.startswith("02") else "11"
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
                f"https://www.bea.gov/sites/default/files/20{date[2:]}-{month}/{name}",
            ]
        )
        p.write_bytes(data)
    return p


def verify(page, table):
    years = table[4][2:10]
    months = table[5][2:10]
    columns = [str(y) + " " + m for y, m in zip(years, months, strict=True)]
    check(len(set(map(fold, columns))) == 8, "Unexpected periods")
    words = sorted(page.get_text("words"), key=lambda w: (round(w[1]), w[0]))
    amounts = [w for w in words if re.fullmatch(r"-?[0-9,]+\.\d", w[4])]
    check(len(amounts) >= 344, "Amount count")
    labels = [w for w in words if w[1] < amounts[0][1] - 2 and w[0] > 260]
    ym = [w[4] for w in labels if re.fullmatch("20[0-9]{2}", w[4]) and w[1] > 50]
    check(ym == list(dict.fromkeys(map(str, years))), f"Years {ym} {years}")
    mm = [
        fold(w[4])
        for w in sorted(labels, key=lambda w: w[0])
        if w[1] > 50 and fold(w[4]) in set(map(fold, months))
    ]
    check(mm == list(map(fold, months)), f"Months {mm} {months}")
    rows, boxes = [], []
    for i, entry in enumerate(table[6:49]):
        check(entry[0] == i + 1, "Wrong row sequence")
        cells = amounts[8 * i : 8 * i + 8]
        vals = []
        coords = []
        for j, (w, value) in enumerate(zip(cells, entry[2:10], strict=True)):
            check(abs(cells[0][1] - w[1]) < 1 and abs(w[2] - amounts[j][2]) < 8, "Cell alignment")
            check(
                Decimal(str(value)) == Decimal(w[4].replace(",", "")),
                f"Amount {i + 1} {j} {value} {w[4]}",
            )
            vals.append(w[4])
            coords.append([round(x, 2) for x in w[:4]])
        rows.append([entry[1], vals])
        boxes.append(coords)
    check(len(set(label(s) for s, _ in rows)) == 43, "Row collision")
    return columns, rows, boxes


def corroborate(file, rows):
    text = subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
    values = re.findall(r"-?[0-9,]+\.\d\b", text)
    check(values[:344] == [v for _, row in rows for v in row], "Poppler disagrees")
    for i, (name, _) in enumerate(rows, 1):
        needle = re.sub("[^a-z]", "", name.casefold())
        check(needle in re.sub("[^a-z]", "", text.casefold()), f"Unseen stub {i} {name}")


def build(work):
    work.mkdir(parents=True, exist_ok=True)
    out = work / "pdfs"
    out.mkdir(exist_ok=True)
    key = {}
    sources = {}
    for date in PANEL:
        src = download(work, date, "pdf")
        companion = download(work, date, "xlsx")
        book = openpyxl.load_workbook(companion, data_only=True, read_only=True)
        doc = pdf.open(src)
        entry = sources[date] = dict(
            pdf=sha(src.read_bytes()), workbook=sha(companion.read_bytes())
        )
        for j in (1, 3 if date in ("0222", "0223") else 2):
            page = doc[4 + j]
            tab = list(book[f"Table {j}"].iter_rows(values_only=True))
            check(
                "Personal Income and Its Disposition" in tab[1][0] and "Months" in tab[1][0],
                "Wrong schedule",
            )
            check(("Change" in tab[1][0]) == (j != 1), "Wrong measure")
            cols, rows, boxes = verify(page, tab)
            stem = f"v{len(key):03d}"
            single = pdf.open()
            single.insert_pdf(doc, from_page=page.number, to_page=page.number)
            data = single.tobytes(garbage=4, deflate=True, no_new_id=True)
            file = out / (stem + ".pdf")
            file.write_bytes(data)
            check(
                pdf.open(file)[0].get_pixmap().samples == page.get_pixmap().samples,
                "Changed rendering",
            )
            corroborate(file, rows)
            kind = "level" if j == 1 else "change"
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
