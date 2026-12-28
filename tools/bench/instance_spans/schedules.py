"""Create a pair of unruled payroll ledgers with a moving department boundary."""

import io
import json
import sys
from pathlib import Path

from blake3 import blake3
from reportlab.pdfgen.canvas import Canvas


def make(widths):
    stream = io.BytesIO()
    c = Canvas(stream, pagesize=(792, 384), invariant=1)
    c.setFont("Times-Bold", 13)
    c.drawString(18, 359, "Personnel accruals in USD")
    c.setFont("Helvetica", 10)
    c.drawString(18, 337, "Contract ledger from the regional office")
    c.drawString(18, 301, "Category")
    names = ("Services", "Logistics", "Support")
    leaves = ("Mon", "Tue", "Wed", "Thu", "Fri", "Mon", "Tue")
    groups = []
    start = 0
    for title, width in zip(names, widths, strict=True):
        c.drawCentredString(180 + 91 * (start + (width - 1) / 2), 312, title)
        groups.extend([title] * width)
        start += width
    for col, leaf in enumerate(leaves):
        c.drawCentredString(180 + 91 * col, 290, leaf)
    amounts = []
    empty = []
    for row, label in enumerate(
        (
            "Wages",
            "Overtime",
            "Retention",
            "Shift premium",
            "Holiday",
            "Travel",
            "Meals",
            "Training",
            "Other",
        )
    ):
        y = 116 + row * 26
        c.drawString(18, 384 - y, label)
        for col, path in enumerate(zip(groups, leaves, strict=True)):
            x = 180 + 91 * col
            cell = dict(
                box=[x - 45, y - 15, x + 45, y + 8], label=label, pos=[1, row, col], path=list(path)
            )
            if row in (1, 4, 7) and (col + row) % 4 == 2:
                empty.append(cell)
                continue
            cents = 51701 + 93 * row**2 + 7109 * col**2 + 5797 * row
            negative = (row + 2 * col) % 5 == 1
            raw = f"{cents // 100:,}.{cents % 100:02d}"
            signed = ("-" if negative else "") + raw
            c.drawRightString(x + 24, 384 - y, signed)
            amounts.append(
                dict(**cell, printed=signed, decimal=signed.replace(",", ""), negative=negative)
            )
    c.showPage()
    c.save()
    data = stream.getvalue()
    return data, dict(
        source_blake3=blake3(data).hexdigest(), pages=[dict(amounts=amounts, empty=empty)]
    )


def main(root):
    out = root / "pdfs"
    out.mkdir(parents=True)
    docs = {}
    for name, widths in (("east", (4, 1, 2)), ("west", (2, 3, 2))):
        pdf, doc = make(widths)
        docs[name] = doc
        (out / (name + ".pdf")).write_bytes(pdf)
    (root / "key.json").write_text(json.dumps(docs, sort_keys=True) + "\n")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
