"""Freeze BLS CPI Tables 1 and 3 from published PDF and matching HTML records."""

import argparse
import hashlib
import json
import re
import subprocess
from collections import Counter
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from lxml import html

PANEL = {
    "01122023": [8, 16],
    "01112024": [9, 17],
    "04102024": [9, 17],
    "07112024": [9, 17],
    "10102024": [9, 17],
    "01152025": [10, 18],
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
    return re.sub("[^a-z0-9]", "", text.casefold())


def label(text):
    return re.sub("[1-9]+$", "", fold(text))


def download(work, date, ext):
    name = f"cpi_{date}.{ext}"
    p = work / name
    if not p.exists():
        data = subprocess.check_output(
            [
                "curl",
                "-qfsSL",
                "--max-time",
                "90",
                "--max-filesize",
                "5000000",
                "--proto",
                "=https",
                f"https://www.bls.gov/news.release/archives/{name}",
            ]
        )
        p.write_bytes(data)
    return p


def table(tree, which):
    (t,) = tree.xpath(f'//table[@id="cpipress{which}"]')
    groups, leaves, *body = t.xpath(".//tr")

    def strings(row):
        return [
            " ".join(cell.text_content().split()) for cell in row if hasattr(cell, "text_content")
        ]

    parents = strings(groups)
    children = strings(leaves)
    check([int(c.get("colspan", "1")) for c in groups] == [1, 1, 3, 2, 3], "Changed group widths")
    check(len(children) == 8, "Changed leaves")
    columns = [parents[1]] + [
        parents[2 if i < 3 else 3 if i < 5 else 4] + " " + s for i, s in enumerate(children)
    ]
    rows = []
    for row in body:
        values = strings(row)
        if len(values) == 1 and (not values[0] or values[0].startswith("Footnotes")):
            continue
        check(len(values) == 10, f"Unknown row {values[:1]}")
        rows.append([values[0], [v if v else None for v in values[1:]]])
    check(len(rows) == {1: 37, 3: 44}[which], "Unexpected row count")
    check(
        len(set(label(r[0]) for r in rows)) == len(rows) and len(set(map(fold, columns))) == 9,
        "Key collision",
    )
    return parents, children, columns, rows


def verify(page, parents, children, rows):
    """Use published text and geometry, with independent 2D slot ordinals."""
    words = sorted(page.get_text("words"), key=lambda w: (w[1], w[0]))
    amounts = [w for w in words if re.fullmatch(r"-?[\d,]+\.\d+", w[4])]
    check(len(amounts) == sum(bool(s) for _, row in rows for s in row), "Amount count")
    head = [w for w in words if 65 < w[1] < 130 and w[0] > 200]
    check(
        Counter(fold("".join(w[4] for w in head)))
        == Counter(fold("".join(parents[1:] + children))),
        "Header character mismatch",
    )
    centers = [(w[0] + w[2]) / 2 for w in amounts[:9]]
    check(
        all(30 < b - a < 50 for a, b in zip(centers, centers[1:], strict=False)),
        "Unexpected column geometry",
    )

    def lane(w):
        return min(range(9), key=lambda i: abs((w[0] + w[2]) / 2 - centers[i]))

    for j, expected in enumerate([parents[1]] + children):
        actual = "".join(w[4] for w in head if lane(w) == j and (j == 0 or w[1] > 90))
        check(fold(expected) == fold(actual), f"Period {j} mismatch {actual!r} {expected!r}")
    boxes = []
    bottom = 130
    k = 0
    for name, values in rows:
        y = amounts[k][1]
        displayed = "".join(
            w[4]
            for w in sorted(
                (q for q in words if bottom < q[1] <= y + 1 and q[0] < 205),
                key=lambda q: (int((q[1] - y + 5) // 10), q[0]),
            )
        )
        check(label(name) == label(displayed), f"Stub {name} differs from {displayed}")
        bottom = y + 1
        row = []
        for j, raw in enumerate(values):
            if raw is None:
                row.append(None)
                continue
            w = amounts[k]
            check(
                abs(w[1] - y) < 0.5 and lane(w) == j and w[4] == raw,
                f"Cell disagreement {name} {raw} {w[4]}",
            )
            row.append([round(x, 2) for x in w[:4]])
            k += 1
        boxes.append(row)
    return boxes


def build(work):
    work.mkdir(parents=True, exist_ok=True)
    out = work / "pdfs"
    out.mkdir(exist_ok=True)
    key = {}
    sources = {}
    for date, pages in PANEL.items():
        src = download(work, date, "pdf")
        companion = download(work, date, "htm")
        tree = html.parse(str(companion))
        doc = pdf.open(src)
        entry = sources[date] = dict(pdf=sha(src.read_bytes()), pages=pages)
        for which, number in zip([1, 3], pages, strict=True):
            page = doc[number - 1]
            check(page.get_text().strip().startswith(f"Table {which}."), "Unexpected source")
            parents, children, cols, rows = table(tree, which)
            boxes = verify(page, parents, children, rows)
            entry[f"table_{which}"] = digest([parents, children, rows])
            stem = f"u{len(key):03d}"
            single = pdf.open()
            single.insert_pdf(doc, from_page=number - 1, to_page=number - 1)
            data = single.tobytes(garbage=4, deflate=True, no_new_id=True)
            file = out / (stem + ".pdf")
            file.write_bytes(data)
            check(
                pdf.open(file)[0].get_pixmap().samples == page.get_pixmap().samples,
                "Changed rendering",
            )
            text = subprocess.check_output(["pdftotext", "-layout", str(file), "-"]).decode()
            check(
                re.findall(r"-?[0-9,]+\.\d+", text)
                == [s for _, values in rows for s in values if s],
                "Poppler disagreement",
            )
            key[stem] = dict(
                date=date,
                family=f"table_{which}",
                physical_page=number,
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
