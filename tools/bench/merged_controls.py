#!/usr/bin/env python3
"""Build 24 deterministic synthetic tables with two header levels.

Python 3.12, ReportLab 4.4.10, PyMuPDF 1.26.6. Run with a fresh output root
or directly next to an empty cases destination. No model or external inputs.
"""

import argparse
import json
from hashlib import sha256
from html import escape
from pathlib import Path
from random import Random

import fitz
from reportlab.lib.colors import HexColor
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

# Each group names a single anchor and the leaves occupying its full width.
SCHEMAS = [
    [
        ("Roaster", ["Blend"]),
        ("Contract mix (kg)", ["Retail", "Bulk", "Sample"]),
        ("Settlement", ["Rate per kg", "Payable"]),
    ],
    [
        ("Service area", ["Desk", "Shift"]),
        ("Tickets", ["At start", "Opened", "Resolved", "At close"]),
    ],
    [
        ("Banquet", ["Event"]),
        ("Bookings", ["Adults", "Youth"]),
        ("Menu charges", ["Meals", "Drinks"]),
        ("Event bill", ["Service", "Total"]),
    ],
    [
        ("Course details", ["Pool", "Level"]),
        ("Enrollment", ["Booked", "Attended"]),
        ("Follow up", ["Absent"]),
    ],
    [
        ("Crop", ["Variety"]),
        ("Harvest (t)", ["Gross", "Rejects", "Net"]),
        ("Farm value", ["Per tonne", "Revenue"]),
    ],
    [
        ("Rental", ["Vehicle"]),
        ("Meter (km)", ["Out", "In"]),
        ("Billing", ["Distance", "Rate", "Due"]),
    ],
]

NAMES = [
    [
        "Spring Mill",
        "Copper Oak",
        "Daybreak",
        "Lakeside",
        "Harbor Mist",
        "Red Brick",
        "Garden House",
        "Rainforest",
        "Silver Hill",
        "South Bank",
    ],
    [
        "Onboarding",
        "Accounts",
        "Directory",
        "Messaging",
        "Workstations",
        "Network",
        "Remote access",
        "Mobile",
        "Print room",
        "Facilities",
    ],
    [
        "Farm supper",
        "Design forum",
        "Awards lunch",
        "Autumn fair",
        "Alumni night",
        "Arts dinner",
        "Civic lunch",
        "River cruise",
        "Charity gala",
        "Winter show",
    ],
    [
        "Walnut Park",
        "Town Center",
        "Oak Avenue",
        "Lake End",
        "Stonegate",
        "Upper Ridge",
        "West Port",
        "Market Lane",
        "Grove Road",
        "Eagle Bay",
    ],
    [
        "Blue Lake",
        "Early King",
        "Sunrise",
        "Snow Pearl",
        "Golden Bell",
        "Pioneer",
        "Winter Red",
        "Cedar Star",
        "Jade Crest",
        "Highland",
    ],
    [
        "Estate",
        "Luton van",
        "Panel van",
        "Hatchback",
        "Sedan",
        "Minibus",
        "Roadster",
        "Cargo van",
        "Coupe",
        "Pickup",
    ],
]


def money(cents, sign):
    return f"{sign}{cents // 100:,}.{cents % 100:02}"


def record(kind, name, j, run, rng):
    count = rng.randint
    if kind == 0:
        weight = [count(45, 295), count(300, 1600), count(2, 50)]
        rate = count(810, 3200)
        return [
            name,
            *[str(w) for w in weight],
            money(rate, "$"),
            money(rate * sum(weight), "$"),
        ]
    if kind == 1:
        start = count(5, 40)
        received = count(25, 120)
        resolved = count(received // 2, start + received)
        return [
            name,
            ["Morning", "Evening", "Night"][(run + j) % 3],
            str(start),
            str(received),
            str(resolved),
            str(start + received - resolved),
        ]
    if kind == 2:
        adults, youth = count(50, 275), count(7, 45)
        food = adults * 3550 + youth * 1700
        drinks = (adults + youth) * 825
        service = (food + drinks + 5) // 10
        return [
            name,
            str(adults),
            str(youth),
            money(food, "£"),
            money(drinks, "£"),
            money(service, "£"),
            money(food + drinks + service, "£"),
        ]
    if kind == 3:
        booked = count(16, 32)
        present = booked - count(0, 7)
        return [
            name,
            ["Novice", "Bronze", "Silver", "Gold"][(run + j) % 4],
            str(booked),
            str(present),
            str(booked - present),
        ]
    if kind == 4:
        gross = count(780, 12000)
        rejected = count(20, gross // 5)
        tonnes = gross - rejected
        rate = count(130, 560)
        return [
            name,
            *[f"{t // 100}.{t % 100:02}" for t in (gross, rejected, tonnes)],
            money(100 * rate, "€"),
            money(tonnes * rate, "€"),
        ]
    meter = count(2500, 120000)
    distance = count(21, 935)
    rate = [39, 44, 51, 65][j % 4]
    return [
        name,
        f"{meter:,}",
        f"{meter + distance:,}",
        str(distance),
        money(rate, "$"),
        money(distance * rate, "$"),
    ]


def build(kind, run, rng):
    specs = SCHEMAS[kind]
    primary = [(title, len(sub)) for title, sub in specs]
    leaves = [(s, 1) for _, sub in specs for s in sub]
    n = 5 + ((kind + run) % 5)
    rows = [primary, leaves]
    for j, name in enumerate(rng.sample(NAMES[kind], n)):
        rows.append([(s, 1) for s in record(kind, name, j, run, rng)])
    cols = len(leaves)
    anchors = []
    matrix = []
    for i, row in enumerate(rows):
        line = []
        for text, span in row:
            assert text and text == text.strip()
            anchors.append(
                dict(
                    row=i,
                    col=len(line),
                    rowspan=1,
                    colspan=span,
                    header=i < 2,
                    text=text,
                )
            )
            line.extend([text] + [""] * (span - 1))
        assert len(line) == cols
        matrix.append(line)
    assert (
        sum(s == "" for row in matrix for s in row)
        == sum(span - 1 for _, span in primary)
        > 0
    )
    return dict(rows=len(rows), cols=cols, cells=anchors, matrix=matrix)


def as_html(truth):
    out = ["<table>", "<thead>"]
    for r in range(truth["rows"]):
        if r == 2:
            out.extend(["</thead>", "<tbody>"])
        out.append("<tr>")
        for cell in truth["cells"]:
            if cell["row"] != r:
                continue
            tag = "th" if cell["header"] else "td"
            span = cell["colspan"]
            attr = f' colspan="{span}"' if span > 1 else ""
            out.append(f"<{tag}{attr}>{escape(cell['text'])}</{tag}>")
        out.append("</tr>")
    return "\n".join(out + ["</tbody>", "</table>", ""])


def draw(pdf, truth, run, rng):
    regular, bold = [("Helvetica", "Helvetica-Bold"), ("Times-Roman", "Times-Bold")][
        run % 2
    ]
    size = rng.choice([10.0, 10.5, 11.0, 11.5])
    n, m = truth["rows"], truth["cols"]
    cells = truth["cells"]
    # Leaf widths first. Distribute extra space required by each group uniformly.
    widths = [50.0] * m
    for c in sorted(cells, key=lambda c: c["colspan"]):
        j, k = c["col"], c["colspan"]
        face = bold if c["header"] else regular
        need = stringWidth(c["text"], face, size) + 16
        extra = max(0, need - sum(widths[j : j + k])) / k
        for x in range(j, j + k):
            widths[x] += extra
    heights = [25.0, 22.0] + [rng.choice([19.0, 21.0, 23.0])] * (n - 2)
    margin = 13.0
    xs = [margin + sum(widths[:j]) for j in range(m + 1)]
    ys = [margin + sum(heights[i:]) for i in range(n + 1)]
    w, h = xs[-1] + margin, ys[0] + margin
    canvas = Canvas(str(pdf), pagesize=(w, h), invariant=1, pageCompression=1)
    canvas.setTitle("Synthetic schedule")
    canvas.setStrokeColor(HexColor("#536471"))
    canvas.setLineWidth(0.65)
    boxes = []
    for c in cells:
        r, j, k = c["row"], c["col"], c["colspan"]
        x0, x1 = xs[j], xs[j + k]
        bottom, top = ys[r + 1], ys[r]
        shade = (
            ("#dfe7ef" if r == 0 else "#eff4f7")
            if r < 2
            else ("#f3f6f8" if run == 2 and r % 2 == 1 else "#ffffff")
        )
        if run == 1:
            shade = "#ffffff"
        canvas.setFillColor(HexColor(shade))
        canvas.rect(x0, bottom, x1 - x0, top - bottom, stroke=0, fill=1)
        face = bold if c["header"] else regular
        canvas.setFont(face, size)
        canvas.setFillColor(HexColor("#142535"))
        text = c["text"]
        advance = stringWidth(text, face, size)
        if c["header"]:
            xx = (x0 + x1 - advance) / 2
        elif any(ch.isdigit() for ch in text):
            xx = x1 - 8 - advance
        else:
            xx = x0 + 8
        yy = (top + bottom) / 2 - 0.32 * size
        assert x0 + 7.99 <= xx < xx + advance <= x1 - 7.99
        canvas.drawString(xx, yy, text)
        boxes.append((x0, h - top, x1, h - bottom))
    # The first divider respects only group boundaries. Each stem terminates at its header.
    for i, y in enumerate(ys):
        if run in (0, 1) or i <= 2 or i == n:
            canvas.line(xs[0], y, xs[-1], y)
    group_starts = {c["col"] for c in cells if c["row"] == 0} | {m}
    for j, x in enumerate(xs):
        y_top = ys[0] if j in group_starts else ys[1]
        y_low = ys[-1] if run in (0, 3) else ys[2]
        canvas.line(x, y_low, x, y_top)
    canvas.showPage()
    canvas.save()
    return boxes


def verify(pdf, truth, boxes):
    with fitz.open(pdf) as doc:
        assert len(doc) == 1
        glyphs = [
            g
            for b in doc[0].get_text("rawdict", flags=0)["blocks"]
            for line in b.get("lines", [])
            for s in line["spans"]
            for g in s["chars"]
        ]
        recovered = [""] * len(boxes)
        for glyph in glyphs:
            x0, y0, x1, y1 = glyph["bbox"]
            cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
            owners = [
                k
                for k, (left, t, r, b) in enumerate(boxes)
                if left < cx < r and t < cy < b
            ]
            assert len(owners) == 1
            index = owners[0]
            left, t, r, b = boxes[index]
            assert left <= x0 <= x1 <= r and t - 0.1 <= y0 <= y1 <= b + 0.1
            recovered[index] += glyph["c"]
        assert recovered == [c["text"] for c in truth["cells"]]


def dump(path, record):
    path.write_text(
        json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("root", nargs="?", type=Path, default=Path(__file__).parent)
    root = ap.parse_args().root
    destination = root / "cases"
    if (root / "manifest.json").exists():
        ap.error("Choose a fresh output root")
    destination.mkdir(parents=True)
    plan = [(kind, run) for kind in range(6) for run in range(4)]
    Random(710059).shuffle(plan)  # noqa: S311 - Reproducible benchmark sampling.
    records = []
    for i, (kind, run) in enumerate(plan):
        rng = Random(990701 + run * 51 + kind)  # noqa: S311 - Reproducible benchmark sampling.
        truth = build(kind, run, rng)
        pdf = destination / f"{i:03d}.pdf"
        verify(pdf, truth, draw(pdf, truth, run, rng))
        dump(pdf.with_suffix(".json"), truth)
        pdf.with_suffix(".txt").write_text(as_html(truth), encoding="utf-8")
        hashes = {
            suffix: sha256(pdf.with_suffix("." + suffix).read_bytes()).hexdigest()
            for suffix in ("pdf", "json", "txt")
        }
        records.append(
            dict(id=pdf.stem, rows=truth["rows"], cols=truth["cols"], sha256=hashes)
        )
    dump(
        root / "manifest.json",
        dict(
            schema=1,
            generator_sha256=sha256(Path(__file__).read_bytes()).hexdigest(),
            cases=records,
        ),
    )


if __name__ == "__main__":
    main()
