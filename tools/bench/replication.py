#!/usr/bin/env python3
"""Generate a standalone, deterministic replication set. All records are fictional.

Run python3 replication.py NEW_DIRECTORY with Python 3.12, ReportLab 4.4.10
and fonttools 4.61.1. Fonts come from the ReportLab wheel. Requires no network,
previous examples, predictions, labels or files from other experiments.
"""

import argparse
import json
from datetime import date, timedelta
from functools import cache
from pathlib import Path
from random import Random

import reportlab
from fontTools.ttLib import TTFont as Typeface
from reportlab.lib.colors import HexColor
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

# Each field declares a heading, alignment and optional display weight.
FIELDS = (
    ("Waybill:l", "Origin:c", "Cargo:li", "kg:r", "Air fee:rb", "Cutoff:c"),
    ("Period:l", "Site:li", "Read:c", "Meter:l", "kWh:r", "Tariff:c", "Net:rb"),
    ("Toll:rb", "Class:c", "Gate:l", "Tag ID:l", "Posted:c"),
    ("Screen:c", "Show date:l", "Seats:r", "Rate:r", "Gross:rb", "Batch:l", "House:li"),
    ("Run ID:l", "Booked:c", "Stock:l", "Sheets:r", "Sides:c", "Yen:rb"),
    ("Royalty:rb", "ISRC:l", "Channel:li", "Plays:r", "Released:c", "Region:c"),
)
MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
FACES = ("Vera", "VeraBd", "VeraIt", "VeraBI")


def calendar(day, form):
    m = MONTHS[day.month - 1]
    return (
        f"{day:%Y-%m-%d}",
        f"{day:%d}.{day:%m}.{day:%Y}",
        f"{day.day:02}-{m}-{day.year % 100:02}",
        f"{m} {day.day:02} {day.year}",
    )[form]


def price(cents, currency):
    whole, remainder = divmod(cents, 100)
    if currency == "EUR":
        return f"{whole:,}".replace(",", ".") + f",{remainder:02} €"
    return f"{currency}{whole:,}.{remainder:02}"


def matrix(domain, series, rng):
    headings, specs = zip(*(col.split(":") for col in FIELDS[domain]), strict=True)
    n = rng.randint(8, 16)
    year = rng.randint(2019, 2025)
    first = date(year, rng.randint(1, 10), rng.randint(1, 14))
    offset = rng.randint(11000, 97000)
    date_form = rng.randrange(4)

    def day(k):
        return calendar(first + timedelta(days=k), date_form)

    data = []
    for i in range(n):
        # Adjacent transactions often share a date, contract, rate or quantity.
        posted = day(i // 3)
        tag = offset + i
        base = offset + i // 2
        if domain == 0:
            prefix = ["020", "057", "081", "139"][series % 4]
            serial = 3800000 + tag
            waybill = f"{prefix}-{serial:07}{serial % 7}"
            code, cargo, rate = [
                ("AMS", "Fresh flowers", 375),
                ("OSL", "Seafood", 425),
                ("ZRH", "Optical parts", 610),
                ("LIS", "Express bags", 525),
            ][(i // 2 + series) % 4]
            kilos = rng.choice([145, 250, 250, 480, 540, 900, 1250, 1700])
            row = [
                waybill,
                code,
                cargo,
                f"{kilos:,}",
                price(rate * kilos, "EUR"),
                posted,
            ]
        elif domain == 1:
            site = ["Old Mill", "Dock Road", "West Annex", "Hill Park"][
                (i // 3 + series) % 4
            ]
            meter = f"E{year % 100:02}{(tag * 237) % 100000000:08}"
            tariff, mills = [("B12", 193), ("A04", 216), ("C39", 238)][(i // 2) % 3]
            used = 50 * rng.randrange(8, 601)
            total = price(used * mills // 10, "£")
            row = [
                f"{year}/{first.month:02}",
                site,
                posted,
                meter,
                f"{used:,}",
                tariff,
                total,
            ]
        elif domain == 2:
            kind, fee = [("2A", 450), ("2B", 675), ("3C", 1150), ("5D", 2200)][
                (i // 2 + series) % 4
            ]
            if i % 2 == 0:
                crossings = rng.sample(
                    ["Bay East", "Bay West", "Quarry", "Fish Pier", "Hill Pass"], 2
                )
            gate = crossings[i % 2]
            transponder = f"{series + 1:03}-{base * 137:08}-{base % 10}"
            row = [price(fee, "$"), kind, gate, transponder, posted]
        elif domain == 3:
            house = ["Park Lane", "Crescent", "River View"][(i // 3 + series) % 3]
            screen = f"{i % 3 + 1:02}"
            seats = rng.randrange(35, 365)
            fee = [1025, 1150, 1250, 1575][(i // 2 + series) % 4]
            batch = f"BX{year % 100:02}{tag:05}/{screen}"
            row = [
                screen,
                posted,
                str(seats),
                price(fee, "$"),
                price(seats * fee, "$"),
                batch,
                house,
            ]
        elif domain == 4:
            stock, yen = [
                ("Coated 90", 8),
                ("Ivory 120", 11),
                ("Matte 70", 7),
                ("Satin 110", 13),
            ][(i // 2 + series) % 4]
            sheets = rng.choice([500, 750, 1000, 1000, 2500, 5000, 12500, 20000])
            sides = rng.choice([1, 2])
            amount = sheets * (yen + 3 * sides)
            row = [
                f"JP{year % 100:02}-{tag:05}P",
                posted,
                stock,
                f"{sheets:,}",
                str(sides),
                f"¥{amount:,}",
            ]
        else:
            code = f"GBX7P{year % 100:02}{base:05}"
            network, mills = [("On demand", 5), ("Radio", 3), ("Video", 4)][i % 3]
            plays = rng.randint(900, 980000)
            payout = price((plays * mills + 5) // 10, "£")
            country = rng.choice(["GB", "NZ", "IE", "AU", "CA"])
            row = [payout, code, network, f"{plays:,}", day(i // 2), country]
        data.append(row)
    # Rotating adjacent column blocks preserves each field's formatting.
    cut = (series // 3) % len(specs)

    def rotate(row):
        return list(row[cut:]) + list(row[:cut])

    matrix = [rotate(headings), *(rotate(row) for row in data)]
    assert len(set(tuple(r) for r in data)) == n
    assert all(len(r) == len(specs) for r in matrix)
    return matrix, rotate(specs)


def register():
    folder = Path(reportlab.__file__).parent / "fonts"
    for name in FACES:
        pdfmetrics.registerFont(TTFont(name, str(folder / f"{name}.ttf")))


@cache
def font_info(face):
    return Typeface(str(Path(reportlab.__file__).parent / "fonts" / f"{face}.ttf"))


@cache
def extents(text, face):
    # Check each glyph at source using the actual embedded font. Reserve overhangs.
    font = font_info(face)
    cmap = font.getBestCmap()
    units = font["head"].unitsPerEm
    pen = left = right = high = low = 0
    for char in text:
        glyph_name = cmap[ord(char)]
        assert glyph_name != ".notdef"
        glyph = font["glyf"][glyph_name]
        if glyph.numberOfContours:
            left = min(left, pen + glyph.xMin)
            right = max(right, pen + glyph.xMax)
            high = max(high, glyph.yMax)
            low = min(low, glyph.yMin)
        else:
            assert char == " "
        pen += font["hmtx"][glyph_name][0]
    assert abs(pen / units - pdfmetrics.stringWidth(text, face, 1)) < 0.001
    return left / units, max(right, pen) / units, high / units, low / units


def display(path, matrix, specs, theme, ordering, rng):
    n, m = len(matrix), len(specs)
    font_size = rng.choice([9, 9.5, 10, 10.5, 11])
    title_font = "VeraBI" if theme in (2, 5) else "VeraBd"
    pad = [rng.choice([2.8, 3.5, 4.8, 6.5, 8]) for _ in specs]
    widths = [0] * m
    heights = [0] * n
    cells = {}
    for i, row in enumerate(matrix):
        for j, s in enumerate(row):
            face = (
                title_font
                if i == 0
                else {"b": "VeraBd", "i": "VeraIt"}.get(specs[j][1:], "Vera")
            )
            size = font_size * (0.95 if i == 0 else 1)
            left, right, high, low = [v * size for v in extents(s, face)]
            widths[j] = max(widths[j], right - left + pad[j] * 2)
            heights[i] = max(heights[i], high - low + 5)
            cells[i, j] = (s, face, size, left, right, high, low)
    row_h = max(heights) + rng.choice([0.5, 1.0, 3.2, 5.5])
    row_heights = [row_h + 4] + [row_h] * (n - 1)
    if theme in (3, 4):
        for r in range(4, n, 3):
            row_heights[r] += 3
    border = 16
    w, h = sum(widths), sum(row_heights)
    pdf = Canvas(
        str(path),
        pagesize=(w + border * 2, h + border * 2),
        invariant=1,
        pageCompression=1,
    )
    pdf.setTitle("Synthetic record")
    pdf.translate(border, border)
    x = [sum(widths[:j]) for j in range(m + 1)]
    y = [h - sum(row_heights[:r]) for r in range(n + 1)]
    if theme in (0, 4):
        pdf.setFillColor(HexColor("#213446"))
        pdf.rect(0, y[1], w, row_heights[0], stroke=0, fill=1)
    if theme in (1, 4):
        pdf.setFillColor(HexColor("#ecf2ef"))
        for j, spec in enumerate(specs):
            if spec.endswith("b"):
                pdf.rect(x[j], 0, widths[j], y[1], stroke=0, fill=1)
    pdf.setLineWidth(0.55)
    pdf.setStrokeColor(HexColor("#63727c"))
    if theme == 1:
        for j in range(1, m):
            pdf.line(x[j], 0, x[j], h)
    if theme in (2, 5):
        pdf.line(0, y[1], w, y[1])
        pdf.line(0, y[1] - 1.8, w, y[1] - 1.8)
    if theme == 2:
        pdf.setDash(1, 2)
        for r in range(2, n):
            pdf.line(0, y[r], w, y[r])
        pdf.setDash()
    if theme in (3, 4):
        for r in range(4, n, 3):
            pdf.line(0, y[r], w, y[r])
    if theme == 5:
        pdf.setLineWidth(1)
        pdf.line(0, 0, w, 0)
        pdf.line(0, h, w, h)
    # Report writers may paint by column or by row.
    keys = sorted(cells, key=lambda ij: ij[::-1] if ordering else ij)
    for i, j in keys:
        text, face, size, left, right, high, low = cells[i, j]
        slack = widths[j] - (right - left)
        align = specs[j][0] if i else ("c" if theme in (1, 4) else specs[j][0])
        offset = {"l": pad[j], "c": slack / 2, "r": slack - pad[j]}[align]
        xx = x[j] + offset - left
        yy = (y[i] + y[i + 1]) / 2 - size * 0.30
        assert x[j] + 2.7 <= xx + left < xx + right <= x[j + 1] - 2.7
        assert y[i + 1] + 1.8 <= yy + low < yy + high <= y[i] - 1.8
        pdf.setFont(face, size)
        pdf.setFillColor(
            HexColor("#ffffff" if i == 0 and theme in (0, 4) else "#0e1922")
        )
        pdf.drawString(xx, yy, text)
    pdf.showPage()
    pdf.save()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    target = parser.parse_args().output
    target.mkdir(parents=True)
    register()
    sequence = Random(57299407)  # noqa: S311 - Reproducible benchmark sampling.
    jobs = []
    for domain in range(len(FIELDS)):
        themes = [(theme, order) for theme in range(6) for order in (False, True)]
        sequence.shuffle(themes)
        jobs.extend(
            (domain, series, theme, order)
            for series, (theme, order) in enumerate(themes)
        )
    sequence.shuffle(jobs)
    for k, (domain, series, theme, order) in enumerate(jobs):
        rng = Random(165411 + domain * 103 + series)  # noqa: S311 - Reproducible benchmark sampling.
        values, specs = matrix(domain, series, rng)
        pdf = target / f"{k:03d}.pdf"
        display(pdf, values, specs, theme, order, rng)
        pdf.with_suffix(".json").write_text(
            json.dumps(values, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )


if __name__ == "__main__":
    main()
