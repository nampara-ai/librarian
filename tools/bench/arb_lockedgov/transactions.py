"""Prepare International Transactions tables, with Excel and two PDF transcriptions."""

import argparse
import hashlib
import json
import re
import subprocess
from collections import Counter
from pathlib import Path

import openpyxl
import pymupdf as pdf
from blake3 import blake3

PANEL = {"323": ("2023-12", 17), "325": ("2026-01", 16)}
RANGES = {6: ((1, 45), (46, 86))}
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
    return re.sub(r"(?<=\d)[rp]$", "", s)


def account(text):
    return re.sub("[^a-z0-9]", "", text.casefold())


def download(work, date, ext):
    filename = f"trans{date}.{ext}"
    path = work / filename
    if not path.exists():
        data = subprocess.check_output(
            [
                "curl",
                "-qfsSL",
                "--proto",
                "=https",
                "--max-time",
                "90",
                "--max-filesize",
                "6000000",
                f"https://www.bea.gov/sites/default/files/{PANEL[date][0]}/{filename}",
            ]
        )
        path.write_bytes(data)
    return path


def headings(table, words, scale):
    categories, years, quarters = table[3:6]
    cols = list(map(str, categories[2:5]))
    year = None
    for i in range(5, 10):
        year = years[i] or year
        check(year and quarters[i], "Quarter")
        cols.append(f"{categories[5]} {year} {quarters[i]}")
    cols.append(categories[10])
    check(len(set(map(fold, cols))) == 9, "Repeated period")
    # Verify each printed quarterly year is centered over the same run
    # of quarter labels named in the workbook. Account for wide US exports.
    header = [
        q
        for q in words
        if 76 < q[1] / scale < 98 and 286 < (q[0] + q[2]) / (2 * scale) and q[4] != "Line"
    ]
    # The two Change headings lie six equal column pitches apart. This
    # locates the grid from the publication before reading any amounts.
    left, right = sorted((q[0] + q[2]) / (2 * scale) for q in header if q[4] == "Change:")
    pitch = (right - left) / 6
    origin = left - 2 * pitch
    check(28 < pitch < 31 and 300 < origin < 304, "Unrecognized grid")
    printed = Counter(account("".join(q[4] for q in header)))
    expected = Counter(
        account("".join(str(v) for r in table[3:6] for v in r[2:11] if v is not None))
    )
    check(printed == expected, f"Caption disagreement {printed - expected} {expected - printed}")
    for i in range(5, 10):
        x = origin + pitch * (i - 2)
        check(
            any(
                q[4] == quarters[i].split()[0] and abs((q[0] + q[2]) / (2 * scale) - x) < 5
                for q in header
            ),
            "Quarter position",
        )
        if years[i]:
            end = next((k for k in range(i + 1, 10) if years[k]), 10)
            center = x + pitch * (end - i - 1) / 2
            check(
                any(
                    q[4] == str(years[i]) and abs((q[0] + q[2]) / (2 * scale) - center) < 5
                    for q in header
                ),
                "Year span",
            )
    return cols, origin, pitch


def verify(page, table, lo, hi, file):
    words = page.get_text("words")
    scale = page.rect.width / 612
    cols, origin, pitch = headings(table, words, scale)
    src = [row for row in table if type(row[0]) is int and lo <= row[0] <= hi]
    check([row[0] for row in src] == list(range(lo, hi + 1)), "Incomplete ledger")
    pts = [
        w
        for w in words
        if (origin - pitch / 2) * scale < (w[0] + w[2]) / 2 < (origin + 8.5 * pitch) * scale
        and w[1] > 98 * scale
        and re.fullmatch(r"-?[0-9,]+|\(D\)", w[4])
    ]
    pts.sort(key=lambda q: (round(q[1]), q[0]))
    check(len(pts) == len(src) * 9 + 2, "Page length")
    # The final two tokens in this band are publisher footer pagination.
    check(int(pts[-2][4]) == page.number + 1 and int(pts[-1][4]) == len(page.parent), "Footer")
    poppler = subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
    plain = re.sub(r"\s+", "", poppler)
    rows, boxes = [], []
    for i, line in enumerate(src):
        check(line[0] == line[11], "Line numbers disagree")
        printed = [f"{value:,}" if type(value) is int else value for value in line[2:11]]
        seq = str(line[0]) + line[1] + "".join(printed) + str(line[0])
        check(re.sub(r"\s+", "", seq) in plain, f"Poppler {line[0]}")
        marks = pts[i * 9 : (i + 1) * 9]
        check([w[4] for w in marks] == printed, f"MuPDF {line[0]}")
        values, support = [], []
        for j, w in enumerate(marks):
            check(
                abs(w[1] - marks[0][1]) < 2 * scale
                and abs((w[0] + w[2]) / (2 * scale) - origin - pitch * j) < 13,
                "Cell alignment",
            )
            if w[4] == "(D)":
                values.append(None)
                support.append(None)
            else:
                values.append(w[4])
                support.append([round(z, 2) for z in w[:4]])
        rows.append([line[1].strip(), values])
        boxes.append(support)
    return cols, rows, boxes


def grayscale(file, page):
    return subprocess.check_output(
        [
            "pdftoppm",
            "-f",
            str(page),
            "-l",
            str(page),
            "-scale-to",
            "800",
            "-gray",
            "-singlefile",
            str(file),
        ]
    )


def build(work):
    out = work / "pdfs"
    out.mkdir(exist_ok=True, parents=True)
    key, sources = {}, {}
    for date, (_, first) in PANEL.items():
        src = download(work, date, "pdf")
        companion = download(work, date, "xlsx")
        book = openpyxl.load_workbook(companion, data_only=True, read_only=True)
        doc = pdf.open(src)
        entry = sources[date] = dict(
            pdf=sha(src.read_bytes()), workbook=sha(companion.read_bytes()), pages=[]
        )
        for n, ranges in RANGES.items():
            table = list(book[f"Table {n}"].values)
            for physical, (lo, hi) in enumerate(ranges, first):
                page = doc[physical - 1]
                check(f"Table {n}. U.S." in page.get_text(), "Wrong table")
                stem = f"g{len(key):03d}"
                single = pdf.open()
                single.insert_pdf(doc, from_page=page.number, to_page=page.number)
                data = single.tobytes(garbage=4, deflate=True, no_new_id=True)
                file = out / (stem + ".pdf")
                file.write_bytes(data)
                check(
                    pdf.open(file)[0].get_text("words") == page.get_text("words"),
                    "Word boxes changed",
                )
                check(grayscale(src, physical) == grayscale(file, 1), "Rendering mismatch")
                cols, rows, boxes = verify(page, table, lo, hi, file)
                entry["pages"].append(dict(page=physical, table=n, first=lo, last=hi))
                key[stem] = dict(
                    date=date,
                    family="investment",
                    first_line=lo,
                    physical_page=physical,
                    columns=cols,
                    rows=rows,
                    boxes=boxes,
                    source_blake3=blake3(data).hexdigest(),
                )
        book.close()
    return key, dict(sources=sources, answers=digest(key))


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    work = cli.parse_args().work
    key, manifest = build(work)
    check(manifest == json.loads(MANIFEST.read_bytes()), "Source or answer mismatch")
    (work / "truth.json").write_text(json.dumps(key, sort_keys=True))
    print(manifest["answers"])


if __name__ == "__main__":
    main()
