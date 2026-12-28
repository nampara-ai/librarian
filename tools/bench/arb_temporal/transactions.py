"""Prepare investment positions using Excel and two PDF transcriptions."""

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

PANEL = {
    "325": ("2026-01", 5, 2),
    "123": ("2023-06", 6, 1),
    "223": ("2023-09", 6, 1),
    "422": ("2023-03", 8, 1),
    "322": ("2022-12", 6, 1),
}
TABLES = {1: "historical_two_margins", 2: "forward_single_margin"}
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
    return re.sub(r"(?<=[a-z)])\s*[34]$", "", re.sub("[^a-z0-9)]", "", text.casefold())).replace(
        ")", ""
    )


def download(work, date, ext):
    filename = f"intinv{date}.{ext}"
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


def verify(page, table, n, file):
    src = [r for r in table if str(r[0]).strip().isdecimal()]
    check([int(r[0]) for r in src] == list(range(1, 64)), "Line IDs")
    width = 8
    words = page.get_text("words")
    pts = sorted(
        (w for w in words if re.fullmatch(r"-?[0-9,]+\.\d", w[4])),
        key=lambda w: (round(w[1]), w[0]),
    )
    footer = ["0.0"] if pts[-1][4] == "0.0" else []
    if footer:
        pts.pop()
    if n == 1:
        width = next(i for i, t in enumerate(table[3][2:]) if t == "Line")
    first = next(w[1] for w in words if w[4] == "[Billions")
    h = [
        ((w[0] + w[2]) / 2, w[4])
        for w in words
        if w[4] != "Line" and first + 2 < w[1] < pts[0][1] - 2 and w[0] > 240
    ]

    # The 2025 Q3 PDF misspells this one parent. Preserve the printed
    # heading for both the caption check and the exact target key.
    if n == 2:
        check(table[5][5] == "Other changes in position", "Workbook parent")
        check(any(t == "postion" for _, t in h), "Printed parent")
        table[5] = list(table[5])
        table[5][5] = "Other changes in postion"

    def normal(t):
        return re.sub("[^a-z0-9]", "", t.lower())

    a = Counter(normal("".join(t for x, t in h)))
    b = Counter(
        normal(
            "".join(
                str(v)
                for r in table[3 : 5 if n == 1 else 7]
                for v in r[2 : width + 2]
                if v is not None
            )
        )
    )
    check(a == b, f"Header {a - b} {b - a}")
    cols = []
    if n == 1:
        years = {}
        for i in range(2, width + 2):
            quarter = table[4][i]
            if quarter:
                if table[3][i]:
                    year = str(table[3][i])
                cols.append(f"{year} {quarter.strip()}")
                x = next(
                    x
                    for x, t in h
                    if t == quarter.strip()[:2]
                    and abs(x - (pts[i - 2][0] + pts[i - 2][2]) / 2) < 10
                )
                years.setdefault(year, []).append(x)
            else:
                cols.append(table[3][i])
                check(
                    any(
                        t == "Change:" and abs(x - (pts[i - 2][0] + pts[i - 2][2]) / 2) < 13
                        for x, t in h
                    ),
                    "Change",
                )
        for year, xs in years.items():
            check(any(t == year and abs(x - sum(xs) / len(xs)) < 8 for x, t in h), "Grouped year")
    else:
        for i in range(2, 10):
            path = [table[3][i if i in (2, 9) else 3]]
            if i in range(3, 9):
                path.append(table[4][min(i, 4)])
            if i in range(4, 9):
                path.append(table[5][min(i, 5)])
            if i in range(5, 9):
                path.append(table[6][i])
            cols.append(" ".join(path))
        for i, name in enumerate(
            ("End", "Total", "Financial", "Total", "Price", "Exchange-rate", "valuation", "End")
        ):
            check(
                any(
                    (t == name or (name == "valuation" and t.startswith("n.i.e")))
                    and abs(x - (pts[5 + i][0] + pts[5 + i][2]) / 2) < 14
                    for x, t in h
                ),
                f"Leaf {name}",
            )
    check(len(set(map(fold, cols))) == width, "Duplicate column")
    plain = subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
    figures = re.findall(r"-?[0-9,]+\.\d", plain)
    check(figures == [w[4] for w in pts] + footer, "Poppler transcription")
    alpha = re.sub("[^a-z]", "", plain.lower())
    rows, boxes = [], []
    pos = 0
    centers = (
        [(w[0] + w[2]) / 2 for w in pts[5:13]]
        if n == 2
        else [(w[0] + w[2]) / 2 for w in pts[:width]]
    )
    for r in src:
        label = re.sub("[^a-z]", "", r[1].lower())
        start = alpha.find(label)
        check(start >= 0, f"Label {r[1]}")
        alpha = alpha[start + len(label) :]
        values, refs = [], []
        y = None
        for j, v in enumerate(r[2 : 2 + width]):
            if type(v) not in (float, int):
                check(v in ("…..", ".....", "(3)", "(4)", "(*)", "n.a."), "Missing")
                values.append(None)
                refs.append(None)
                continue
            w = pts[pos]
            pos += 1
            check(w[4] == f"{v:,.1f}", "Amount")
            y = y or w[1]
            check(abs(w[1] - y) < 2 and abs((w[0] + w[2]) / 2 - centers[j]) < 13, "Position")
            values.append(w[4])
            refs.append([round(x, 2) for x in w[:4]])
        rows.append([r[1].strip(), values])
        boxes.append(refs)
    check(pos == len(pts), "Inventory")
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
    for idx, (date, (month, physical, n)) in enumerate(PANEL.items()):
        src = download(work, date, "pdf")
        companion = download(work, date, "xlsx")
        book = openpyxl.load_workbook(companion, data_only=True, read_only=True)
        doc = pdf.open(src)
        entry = sources[date] = dict(
            base=f"https://www.bea.gov/sites/default/files/{month}/intinv{date}",
            pdf=sha(src.read_bytes()),
            workbook=sha(companion.read_bytes()),
            pages=[],
        )
        table = list(book["Table1" if date == "223" else f"Table {n}"].values)
        lo, hi = 1, 63
        page = doc[physical - 1]
        check(f"Table {n}." in page.get_text(), "Wrong table")
        stem = f"t{idx:03d}"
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
        cols, rows, boxes = verify(page, table, n, file)
        entry["pages"].append(dict(page=physical, table=n, first=lo, last=hi))
        key[stem] = dict(
            date=date,
            family=TABLES[n],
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
