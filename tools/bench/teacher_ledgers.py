#!/usr/bin/env python3
"""Generate stand-alone PDF ledgers, 2x PNGs and exact cell labels. Synthetic only."""

import argparse
import json
import random
from pathlib import Path

import fitz
from reportlab.lib.colors import HexColor
from reportlab.pdfgen.canvas import Canvas

TRAIN = [
    (
        "Account",
        [
            "Venue rental",
            "Product sales",
            "Event income",
            "Facility fees",
            "Board income",
            "Delivery income",
            "Other income",
        ],
    ),
    (
        "Cost center",
        [
            "Travel costs",
            "Fuel purchases",
            "Safety supplies",
            "Warehouse fees",
            "Digital ads",
            "Equipment hire",
            "Payroll taxes",
        ],
    ),
    (
        "Division",
        [
            "North region",
            "Metro offices",
            "Direct sales",
            "Western district",
            "Central branch",
            "Rural stores",
            "Online orders",
        ],
    ),
    (
        "Expense",
        [
            "Legal services",
            "Property tax",
            "Bank charges",
            "Vehicle lease",
            "Shop repairs",
            "Insurance fees",
            "Staff training",
        ],
    ),
]
HOLD = [
    "Crate liners",
    "Pressure hose",
    "Bearing kit",
    "Adapter ring",
    "Steel cabinet",
    "Safety valve",
    "Copper pipe",
    "Motor housing",
    "Cotton braid",
    "Tool chest",
    "Paper roll",
]
GAPS = [
    "2021 2022 2023 2024",
    "Q1 Q2 Q3 Q4",
    "Jan Feb Mar Apr",
    "May Jun Jul Aug",
    "2017 2018 2019 2020",
    "2019 2020 2021 2022",
]


def money(cents, symbol):
    return f"{symbol}{cents // 100:,}.{cents % 100:02}"


def matrix(i, held):
    rng = random.Random(77831 + i + held * 100000)  # noqa: S311 - Reproducible benchmark sampling.
    cols = 4 + (i % 2)
    count = 4 + ((i // 2) % 3)
    symbol = ["$", "", "£", "€"][(i + i // 4) % 4]
    if held:
        # Invoice lines differ from financial ledgers in headers, mixed types and widths.
        head = ["Part description", "Units", "Rate", "Amount"]
        if cols == 5:
            head.insert(1, "Bin")
        out = [head]
        for label in rng.sample(HOLD, count):
            qty = rng.randint(2, 77)
            price = rng.randint(150, 63000)
            row = [label, str(qty), money(price, symbol), money(qty * price, symbol)]
            if cols == 5:
                row.insert(1, f"B{rng.randrange(1, 99):02}")
            out.append(row)
        return out
    kind, labels = TRAIN[(i + i // 6) % len(TRAIN)]
    periods = GAPS[(i + i // 4) % len(GAPS)].split()[: cols - 1]
    out = [[kind, *periods]]
    for label in rng.sample(labels, count):
        amounts = [rng.randrange(50, 90000) for _ in periods]
        if i % 6 == 4:
            amounts[-1] = amounts[-2]
        vals = [money(n, symbol) if i % 3 == 1 else f"{symbol}{n:,}" for n in amounts]
        out.append([label, *vals])
    return out


def draw(path, rows, i, held):
    rng = random.Random(93931 + i + held * 100000)  # noqa: S311 - Reproducible benchmark sampling.
    n, m = len(rows), len(rows[0])
    pad = 12
    step = rng.randrange(20, 27)
    widths = (
        ([171, 65, 101, 118] if m == 4 else [155, 53, 56, 92, 109])
        if held
        else [rng.randrange(132, 160)] + [rng.randrange(86, 106) for _ in rows[0][1:]]
    )
    w, h = sum(widths) + 2 * pad, n * step + 2 * pad
    pdf = Canvas(str(path), pagesize=(w, h), invariant=1, pageCompression=1)
    pdf.setTitle("Synthetic inventory" if held else "Synthetic ledger")
    face = "Courier" if held else ("Times-Roman" if (i // 3) % 2 else "Helvetica")
    bold = face.replace("-Roman", "") + "-Bold"
    size = 10 if held else rng.choice([10, 11, 12])
    # Cross all four currency formats with all four line styles once in validation.
    rules = (2 * i + i // 4) % 4 if held else (i + i // 4) % 4
    if held or rules == 3:
        pdf.setFillColor(HexColor("#dbe2eb"))
        pdf.rect(pad, h - pad - step, w - 2 * pad, step, stroke=0, fill=1)
    if held and i % 2:
        for k in range(2, n, 2):
            pdf.setFillColor(HexColor("#eef1f4"))
            pdf.rect(pad, h - pad - step * (k + 1), w - 2 * pad, step, stroke=0, fill=1)
    pdf.setStrokeColor(HexColor("#445563" if held else "#2c3335"))
    pdf.setLineWidth(0.65)
    if rules in (0, 2):
        for k in range(n + 1):
            y = h - pad - k * step
            pdf.line(pad, y, w - pad, y)
        if rules == 0:
            for k in range(m + 1):
                x = pad + sum(widths[:k])
                pdf.line(x, pad, x, h - pad)
    if rules == 3:
        pdf.line(pad, h - pad - step, w - pad, h - pad - step)
    pdf.setFillColor(HexColor("#0b141b"))
    for r, row in enumerate(rows):
        pdf.setFont(bold if r == 0 else face, size)
        y = h - pad - step * (r + 0.5) - size * 0.34
        for c, s in enumerate(row):
            x = pad + sum(widths[:c])
            assert (
                pdf.stringWidth(s, bold if not r else face, size) <= widths[c] - 12
            ), (path, r, c, s)
            if c == 0:
                pdf.drawString(x + 6, y, s)
            elif (r == 0 and (i % 3 == 2 or held)) or (held and c == 1):
                pdf.drawCentredString(x + widths[c] * 0.5, y, s)
            else:
                pdf.drawRightString(x + widths[c] - 6, y, s)
    pdf.showPage()
    pdf.save()
    with fitz.open(path) as doc:
        doc[0].get_pixmap(matrix=fitz.Matrix(2, 2), alpha=False).save(
            path.with_suffix(".png")
        )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    for held, family, count in [(False, "train", 24), (True, "validation", 16)]:
        root = args.directory / family
        root.mkdir(parents=True, exist_ok=True)
        for i in range(count):
            path = root / f"{i:03d}.pdf"
            data = matrix(i, held)
            draw(path, data, i, held)
            path.with_suffix(".json").write_text(
                json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
            )


if __name__ == "__main__":
    main()
