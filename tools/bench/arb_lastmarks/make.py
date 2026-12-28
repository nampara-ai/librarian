"""Vary horizontal separators around fixed monetary signs on tall native schedules."""

import io
import json
import sys
from itertools import product
from pathlib import Path

import pymupdf
from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_blind.make import digest, require, verify  # noqa: E402


def build(i, rule, case, side):
    org, font, size, widths, heads, names = (
        (
            "Slate Mill",
            "Times-BoldItalic",
            10,
            (79, 97, 83),
            ("2025", "2024", "2023"),
            ("North", "South", "East", "West", "Central", "Glade"),
        ),
        (
            "Cobalt Rail",
            "Courier-Oblique",
            8,
            (97, 116, 86, 109),
            ("Inland", "Bank", "Terminal", "Foreign"),
            ("Freight", "Signal", "Coal", "Diesel", "Shop", "Ramp"),
        ),
    )[i]
    x = [15, 113 + 15 * i]
    for d in widths:
        x.append(x[-1] + d)
    top = 86
    line = top + 26
    first = line
    heights = [(43 if i else 40) + k % 3 * 3 for k in range(len(names))]
    bottom = first + 2 * sum(heights)
    height = bottom + 62
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(x[-1] + 15, height), invariant=True, pageCompression=0)
    writes = []
    bounds = []
    labels = []
    amounts = []
    empty = []

    def tx(t):
        return stringWidth(t, font, size)

    def emit(box, parts):
        pdf.setFont(font, size)
        a, b, c, d = box
        last = a
        parts.sort()
        for left, s, y in parts:
            require(last < left and left + tx(s) < c, "Horizontal overflow")
            last = left + tx(s)
            require(b + 0.73 * size < y < d - 0.73 * size, "Vertical overflow")
            writes.append((y, left, s))
        bounds.append((box, " ".join(t for _, t, _ in parts)))

    def label(a, b, c, d, s, y, center=False):
        box = [a, b, c, d]
        emit(box, [((a + c - tx(s)) / 2 if center else a + 3, s, y)])
        labels.append(dict(box=box, text=s))

    def cut(y):
        pdf.line(x[0], height - y, x[-1], height - y)

    label(x[0], 5, x[-1], 31, org + "    Branch adjustments", 18)
    label(
        x[0],
        31,
        x[-1],
        57,
        "Amounts in USD    Fiscal years" if not i else "Settlement ledger    Amounts in USD",
        44,
    )
    label(
        x[0],
        57,
        x[-1],
        82,
        "A separate minus anywhere inside a cell makes its amount negative.",
        69,
    )
    pdf.setLineWidth(0.8 if rule == "full" else 0.5)
    cut(top)
    cut(line)
    label(x[0], top, x[1], line, "Department", line - 13)
    for j, name in enumerate(heads):
        label(x[j + 1], top, x[j + 2], line, name, line - 13, True)
    for j, k in enumerate(x):
        if rule == "full" or j in (0, 1, len(x) - 1):
            pdf.line(k, height - top, k, height - bottom)
    for pair, name in enumerate(names):
        h = heights[pair]
        seam = line + h
        boundary = seam + (size if side == "upper" else -size)
        for row in (0, 1):
            r = 2 * pair + row
            b, d = (line, boundary) if not row else (boundary, line + 2 * h)
            y = line + row * h + h / 2
            stub = name + (" rentals" if row == 0 else " repairs")
            label(x[0], b, x[1], d, stub, y)
            for j, head in enumerate(heads):
                a, c = x[j + 1], x[j + 2]
                box = [a, b, c, d]
                entry = dict(label=stub, path=[head], pos=[1, r, j], box=box)
                missing = pair in (1, 3, 4) and j == (pair + i) % len(heads) and row == pair % 2
                negative = (pair + j) % 3 != 0 and ((side == "upper") == (row == 0))
                parts = []
                right = c - 19
                cent = (
                    1000
                    + int(digest(f"travel/{i}/{pair}/{row if j else 0}/{j}".encode())[:7], 16)
                    % 97500
                )
                digits = f"{cent // 100}.{cent % 100:02d}"
                left = right - tx(digits)
                if negative:
                    # Missing-sibling positions need the same x as the
                    # populated sibling regardless of its magnitude.
                    pos = {
                        "leading": a + 15,
                        "remote": a + 4,
                        "trailing": c - 10,
                        "inline": a + 15,
                    }[case]
                    parts.append((pos, "-", y if case == "inline" else seam))
                if missing:
                    empty.append(dict(**entry, marker=negative))
                else:
                    parts.append((left, digits, y))
                    parts.sort()
                    amounts.append(
                        dict(
                            **entry,
                            negative=negative,
                            decimal=("-" if negative else "") + digits,
                            printed="".join(w for _, w, _ in parts),
                        )
                    )
                emit(box, parts)
        cut(boundary)
        line += 2 * h
        cut(line)
    label(
        x[0],
        bottom + 6,
        x[-1],
        bottom + 29,
        "A dash alone means unavailable. Use the printed row boundaries.",
        bottom + 18,
    )
    label(x[0], bottom + 30, x[-1], bottom + 55, "Departmental supplement    Page 1", bottom + 42)
    for y, left, s in sorted(writes):
        pdf.drawString(left, height - y - 0.34 * size, s)
    pdf.showPage()
    pdf.save()
    data = stream.getvalue()
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        require(not doc.is_repaired and len(doc) == 1, "Invalid PDF")
        verify(doc[0], bounds)
    return data, dict(
        design=org,
        rule=rule,
        case=case,
        side=side,
        source_blake3=blake3(data).hexdigest(),
        pages=[dict(amounts=amounts, empty=empty, labels=labels)],
    )


def make(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for args in product(
        range(2),
        ("full", "horizontal"),
        ("leading", "trailing", "remote", "inline"),
        ("upper", "lower"),
    ):
        data, doc = build(*args)
        stem = "m" + digest(data)[:19]
        require(stem not in key, "Duplicate")
        (folder / (stem + ".pdf")).write_bytes(data)
        key[stem] = doc
    raw = (json.dumps(key, indent=2, sort_keys=True) + "\n").encode()
    (root / "key.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
