#!/usr/bin/env python3
"""Produce 48 deterministic, single-table exhibits with authoritative cell matrices.

Requires Python 3.12 and ReportLab 4.4.10. Uses no input files or model results.
The output directory must be new. All parties, references and charges are fictional.
"""

import argparse
import json
from datetime import date, timedelta
from pathlib import Path
from random import Random

from reportlab.lib.colors import HexColor
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
TASKS = (
    "Initial conference",
    "Evidence review",
    "Witness interview",
    "Draft stipulation",
    "Prepare exhibits",
    "Discovery responses",
    "Record inspection",
    "Motion research",
    "Settlement call",
    "Review transcript",
    "Hearing attendance",
    "Closing letter",
)
COSTS = (
    ("Process service", "item", 8750, 24),
    ("Local travel", "mi", 67, 220),
    ("Transcript copies", "pp", 275, 700),
    ("Consulting expert", "hr", 38500, 22),
    ("Hearing room", "day", 42500, 6),
    ("Trial binders", "set", 4620, 45),
    ("Exhibit enlargements", "pc", 3125, 36),
    ("Certified mail", "env", 564, 25),
    ("Archive retrieval", "box", 1815, 96),
    ("Video conference", "min", 180, 600),
    ("Overnight delivery", "pkg", 2440, 24),
    ("Interpreter", "hr", 22500, 24),
)
EVENTS = (
    "Deposit received",
    "Court filing",
    "Balance transfer",
    "Invoice payment",
    "Retainer applied",
    "Credit received",
    "Expert fees",
    "Travel refund",
    "Counsel payment",
    "Document service",
    "Fee reversal",
    "Courier charge",
)
CREDITS = {0, 2, 5, 7, 10}
VENDORS = (
    "Ash Record Service",
    "Fairfield Court Supply",
    "Cedar Messengers",
    "Bridgefield Discovery",
    "Hill Video Services",
    "Harbor Translators",
    "Cliffside Research",
    "Eastway Logistics",
    "Lake Indexing",
    "West Legal Print",
    "Crossing Archives",
    "Prairie Survey Group",
)
STAFF = ("AK", "RJ", "TL", "WH", "PZ", "CG")
FONTS = (
    ("Times-Roman", "Times-Bold"),
    ("Helvetica", "Helvetica-Bold"),
    ("Courier", "Courier-Bold"),
    ("Times-Roman", "Helvetica-Bold"),
)


def show_date(day, variant):
    mm = MONTHS[day.month - 1]
    return (
        f"{day.day:02} {mm} {day.year}",
        f"{mm} {day.day}, {day.year}",
        f"{day.day} {mm} {day.year % 100:02}",
        f"{day:%m/%d/%Y}",
    )[variant]


def amount(cents, style):
    major, minor = divmod(abs(cents), 100)
    prefix, group, point = (
        ("$", ",", "."),
        ("", " ", "."),
        ("£ ", ",", "."),
        ("€ ", " ", ","),
        ("$ ", "", "."),
        ("", ",", "."),
    )[style]
    integer = f"{major:,}".replace(",", group)
    value = f"{prefix}{integer}{point}{minor:02}"
    return f"({value})" if cents < 0 else value


def make_table(rng, kind, money_style, date_style, count):
    # These are independent schedules, with amounts computed in exact cents.
    header, align = (
        (["Service date", "Work performed", "By", "Hours", "Rate", "Fee"], "llcrrr"),
        (["Disbursement", "Incurred", "Quantity", "Per unit", "Extended"], "llrrr"),
        (["Posted", "Ref.", "Transaction", "Change", "Balance"], "lclrr"),
        (["Payee", "Invoice date", "Gross", "Credit", "Net due"], "llrrr"),
        (
            ["Week ending", "Associate", "Review", "Drafting", "Travel", "Total"],
            "lcrrrr",
        ),
        (["Voucher", "Paid to", "Settlement date", "Paid"], "cllr"),
    )[kind]
    table = [header]
    day = date(rng.randrange(2018, 2026), 1, 1) + timedelta(rng.randrange(0, 212))
    if kind == 4:
        day += timedelta((4 - day.weekday()) % 7)
    balance = rng.randrange(1250000, 4000000)
    selections = rng.sample(range(12), count)
    initial_ref = rng.randrange(1016, 8632)

    def fmt(cents):
        return amount(cents, money_style)

    for i, j in enumerate(selections):
        day += timedelta(7 if kind == 4 else rng.randrange(1, 9))
        when = show_date(day, date_style)
        ref = str(initial_ref + i * 3)
        if kind == 0:
            staff = rng.randrange(len(STAFF))
            tenths = rng.randrange(2, 72)
            rate = [28500, 31500, 19000, 45000, 26500, 22500][staff]
            row = [
                when,
                TASKS[j],
                STAFF[staff],
                f"{tenths / 10:.1f}",
                fmt(rate),
                fmt(rate * tenths // 10),
            ]
        elif kind == 1:
            item, unit, price, limit = COSTS[j]
            n = rng.randrange(1, limit + 1)
            row = [item, when, f"{n} {unit}", fmt(price), fmt(n * price)]
        elif kind == 2:
            delta = rng.randrange(1250, 187500) * (1 if j in CREDITS else -1)
            balance += delta
            row = [when, ref, EVENTS[j], fmt(delta), fmt(balance)]
        elif kind == 3:
            gross = rng.randrange(21750, 2600000)
            credit = -rng.randrange(1200, min(287000, gross))
            row = [VENDORS[j], when, fmt(gross), fmt(credit), fmt(gross + credit)]
        elif kind == 4:
            quarters = [
                rng.randrange(2, 64),
                rng.randrange(1, 76),
                rng.randrange(0, 24),
            ]
            row = [
                when,
                STAFF[j % len(STAFF)],
                *[f"{q / 4:.2f}" for q in quarters + [sum(quarters)]],
            ]
        else:
            row = [f"V-{ref}", VENDORS[j], when, fmt(rng.randrange(1097, 4700000))]
        table.append(row)
    return table, align


def draw_table(path, rows, align, faces, decoration, rng):
    size = rng.choice([9.5, 10.0, 10.5, 11.0])
    step = size + rng.choice([4.5, 6.0, 7.5, 10.0])
    # Use measured glyph advances, including the bold heading of each column.
    # Even in the narrowest setting, adjacent cell boundaries leave 5 pt of air.
    pads = [rng.choice([2.5, 3, 4, 6]) for _ in align]
    widths = [
        2 * pads[c]
        + max(
            stringWidth(row[c], faces[int(r == 0)], size) for r, row in enumerate(rows)
        )
        for c in range(len(align))
    ]
    margin = 13
    width, height = 2 * margin + sum(widths), 2 * margin + len(rows) * step
    pdf = Canvas(str(path), pagesize=(width, height), invariant=1, pageCompression=1)
    pdf.setTitle("Synthetic exhibit")
    pdf.setStrokeColor(HexColor("#4c5962"))
    pdf.setLineWidth(0.55)
    top, right = height - margin, width - margin
    if decoration in (1, 3, 5):
        pdf.setFillColor(HexColor("#e6ebf0"))
        pdf.rect(margin, top - step, sum(widths), step, stroke=0, fill=1)
    if decoration == 3:
        pdf.setFillColor(HexColor("#f2f5f7"))
        for r in range(2, len(rows), 2):
            pdf.rect(margin, top - (r + 1) * step, sum(widths), step, stroke=0, fill=1)
    if decoration in (2, 4, 5):
        for r in range(len(rows) + 1):
            y = top - r * step
            pdf.line(margin, y, right, y)
    if decoration == 1:
        pdf.line(margin, top - step, right, top - step)
    if decoration == 4:
        for c in range(len(align) + 1):
            x = margin + sum(widths[:c])
            pdf.line(x, margin, x, top)
    if decoration == 5:
        x = right - widths[-1]
        pdf.line(x, margin, x, top)
    pdf.setFillColor(HexColor("#101a22"))
    for r, row in enumerate(rows):
        face = faces[int(r == 0)]
        pdf.setFont(face, size)
        y = top - (r + 0.5) * step - 0.32 * size
        left = margin
        for c, text in enumerate(row):
            w = widths[c]
            tw = stringWidth(text, face, size)
            x = (
                left
                + {"l": pads[c], "r": w - pads[c] - tw, "c": (w - tw) / 2}[align[c]]
            )
            assert x >= left + 2.49 and x + tw <= left + w - 2.49
            pdf.drawString(x, y, text)
            left += w
    pdf.showPage()
    pdf.save()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    args.directory.mkdir(parents=True)
    rng = Random(20913851)  # noqa: S311 - Reproducible benchmark sampling.
    plans = []
    for kind in range(6):
        columns = [[i % count for i in range(8)] for count in (6, 4, 4, 6)]
        for col in columns:
            rng.shuffle(col)
        plans.extend((kind, *p) for p in zip(*columns, strict=True))
    rng.shuffle(plans)
    for i, (kind, money, dates, font, decor) in enumerate(plans):
        data, align = make_table(rng, kind, money, dates, rng.randrange(6, 13))
        path = args.directory / f"{i:03d}.pdf"
        draw_table(path, data, align, FONTS[font], decor, rng)
        path.with_suffix(".json").write_text(
            json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )


if __name__ == "__main__":
    main()
