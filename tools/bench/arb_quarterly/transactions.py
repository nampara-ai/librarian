"""Prepare quarterly GDP industry tables, with Excel and two PDF transcriptions."""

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
    "1q24": ("2024-06", 21),
    "2q24": ("2024-09", 23),
    "2q25": ("2025-09", 20),
    "3q24": ("2024-12", 21),
    "4q23": ("2024-03", 22),
}
TABLES = {
    12: "gdp_growth",
    14: "gdp_levels",
    15: "gdp_prices",
    16: "output_growth",
    17: "output_levels",
    18: "output_prices",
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
    return re.sub(r"(?<=\d)[rp]$", "", s)


def account(text):
    return re.sub(r"(?<=industries)[12]$", "", re.sub("[^a-z0-9]", "", text.casefold()))


def download(work, date, ext):
    filename = f"gdp{date}-3rd.{ext}"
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
    level = n in (14, 17)
    width = 15 if level else 19
    pitch = 30 if level else 19.2
    words = page.get_text("words")
    scale = page.rect.width / 612
    pts = sorted(
        (w for w in words if re.fullmatch(r"-?[0-9,]+\.\d", w[4])),
        key=lambda w: (round(w[1]), w[0]),
    )
    check(len(pts) == 32 * width, "Page inventory")
    header = [
        ((w[0] + w[2]) / (2 * scale), w[4])
        for w in words
        if (47 if level else 70) < w[1] / scale < pts[0][1] / scale - 2 and w[4] != "Line"
    ]
    start = min(x for x, t in header if re.fullmatch(r"Q[1-4]", t)) - (1 if level else 3) * pitch
    margins = sorted((w[0] + w[2]) / 2 for w in words if w[4] == "Line")
    check(len(margins) == 2, "Both margins")
    for margin in margins:
        side = sorted(
            (
                w
                for w in words
                if w[4].isdecimal()
                and abs((w[0] + w[2]) / 2 - margin) < 7 * scale
                and w[1] > 98 * scale
            ),
            key=lambda w: w[1],
        )
        check([int(w[4]) for w in side] == list(range(1, 33)), "Printed line IDs")
    # Reconstruct every run of shared parent headings and verify the
    # centers of printed years and quarters against their child columns.
    columns = []
    groups = {}
    for i in range(width):
        path = []
        for row in table[1 : 5 if level else 4]:
            v = str(row[i + 2])
            if path and v == path[-1]:
                continue
            # The annual change year is adjacent to a distinct quarterly year.
            groups.setdefault((i == 12 and level and len(path) == 2, *path, v), []).append(i)
            path.append(v)
        columns.append(" ".join(path))
    check(len(set(map(fold, columns))) == width, "Duplicate column")
    for key, indices in groups.items():
        center = start + pitch * (indices[0] + indices[-1]) / 2
        if re.fullmatch(r"\d{4}|Q\d", key[-1]):
            check(
                any(t == key[-1] and abs(x - center) < 7 for x, t in header),
                f"Header {key} at {center}",
            )
    a = Counter(fold("".join(t for x, t in header)))
    b = Counter(fold("".join(k[-1] for k in groups)))
    check(a == b, f"Header content {a - b}, {b - a}")
    src = [r for r in table if type(r[0]) is int]
    check([r[0] for r in src] == list(range(1, 33)), "Line IDs")
    plain = re.sub(
        r"\s+", "", subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
    )
    # Isolate the alphabetic text to check wrapped stubs even when
    # vertically centered values or superscript marks split their lines.
    alpha = re.sub("[^a-z]", "", plain.lower())
    rows, boxes = [], []
    for i, r in enumerate(src):
        vals = [f"{v:,.1f}" for v in r[2 : 2 + width]]
        seq = "".join(vals) + str(i + 1)
        pos = plain.find(seq)
        check(pos >= 0, f"Poppler figures {i + 1}")
        plain = plain[pos + len(seq) :]
        label = re.sub("[^a-z]", "", r[1].lower())
        pos = alpha.find(label)
        check(pos >= 0, f"Poppler label {r[1]}")
        alpha = alpha[pos + len(label) :]
        marks = pts[i * width : (i + 1) * width]
        check([w[4] for w in marks] == vals, "MuPDF figures")
        for j, w in enumerate(marks):
            check(
                abs(w[1] - marks[0][1]) < 2 * scale
                and abs((w[0] + w[2]) / (2 * scale) - start - pitch * j) < pitch / 2,
                "Cell alignment",
            )
        rows.append([r[1].strip(), vals])
        boxes.append([[round(z, 2) for z in w[:4]] for w in marks])
    return columns, rows, boxes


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
    for idx, (date, (month, first)) in enumerate(PANEL.items()):
        src = download(work, date, "pdf")
        companion = download(work, date, "xlsx")
        book = openpyxl.load_workbook(companion, data_only=True, read_only=True)
        doc = pdf.open(src)
        entry = sources[date] = dict(
            base=f"https://www.bea.gov/sites/default/files/{month}/gdp{date}-3rd",
            pdf=sha(src.read_bytes()),
            workbook=sha(companion.read_bytes()),
            pages=[],
        )
        for j, n in enumerate(TABLES):
            if date in ("2q24", "3q24") and n < 16:
                continue
            table = list(book[f"Table {n}"].values)
            physical = first + n - 12
            lo, hi = 1, 32
            page = doc[physical - 1]
            check(f"Table {n}." in page.get_text(), "Wrong table")
            stem = f"q{idx * 6 + j:03d}"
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
