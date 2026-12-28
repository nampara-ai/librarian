"""Independent matched native PDF statements. Keep generated material private."""

import hashlib
import io
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

import pymupdf
from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

# Each statement has five signed contributions and their sum, across four periods.
DESIGNS = (
    ("Fir Hollow Foods", "Sales by Channel", "Helvetica", "grid", False),
    ("Amber County Port", "Terminal Receipts", "Times-Roman", "horizontal", False),
    ("Moonleaf Transit", "Fare Revenue", "Courier", "open", False),
    ("Larch City Water", "Utility Collections", "Times-Roman", "grid", True),
    ("Brooks Needle Works", "Export Activity", "Helvetica", "horizontal", True),
    ("Stanton Mill Supply", "Store Sales", "Courier", "open", True),
)
LABELS = (
    ("Direct sales", "Retail orders", "Bulk supply", "Custom work", "Returns"),
    ("Dockage", "Storage", "Pilotage", "Handling", "Allowances"),
    ("Suburban fares", "Local trips", "Airport service", "Pass sales", "Refunds"),
    ("Metered charges", "Connection fees", "Fixture rental", "Waste treatment", "Rebates"),
    ("Pacific region", "Atlantic region", "Interior", "Islands", "Adjustments"),
    ("North district", "Central district", "South district", "Outlets", "Discounts"),
)
CASES = (
    "single",
    "bad_total",
    "repeat",
    "changed",
    "offset",
    "new_years",
    "new_entity",
    "scaled",
    "reordered",
    "continued",
)
WIDTH, HEIGHT = 754, 470


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def quantities(design, alternate):
    """Integer USD multiples of ten permit exact scaling into thousands with two places."""
    result = []
    for r in range(5):
        row = []
        for c in range(4):
            data = f"Meadow-9049/{design}/{alternate}/{r}/{c}".encode()
            dollars = 10 * (3500 + int(digest(data)[:8], 16) % 84000)
            row.append(-dollars if r == 4 else dollars)
        result.append(row)
    result.append([sum(values) for values in zip(*result, strict=True)])
    require(all(x > 0 for x in result[-1]), "Nonpositive total")
    return result


def amount(value, scaled, parentheses):
    cents = value // 10 if scaled else value * 100
    require(not scaled or value % 10 == 0, "Lossy conversion")
    units, fraction = divmod(abs(cents), 100)
    digits = f"{units:,}.{fraction:02d}"
    if cents < 0:
        digits = f"({digits})" if parentheses else "-" + digits
    return digits, ("-" if cents < 0 else "") + f"{units}.{fraction:02d}"


def draw(pdf, design, case, page):
    issuer, title, font, lines, tiered = DESIGNS[design]
    second = page == 2
    different = case in ("new_years", "new_entity") and second
    if case == "new_entity" and second:
        issuer = DESIGNS[(design + 1) % len(DESIGNS)][0]
    scaled = case == "scaled" and second
    base = 2011 + design + (6 if case == "new_years" and second else 0)
    periods = [
        [str(base + col // 2), "Q" + str(1 + col % 2)] if tiered else [str(base + col)]
        for col in range(4)
    ]
    values = quantities(design, case if different else "source")
    revised = set()
    focus = (design + 1) % 4
    if case == "bad_total":
        revised.add((5, focus))
        values[5][focus] += 1200
    elif second and case in ("changed", "offset"):
        r = (design + 2) % 5
        revised.add((r, focus))
        values[r][focus] += 2700
        if case == "offset":
            other = (r + 1) % 5
            revised.add((other, focus))
            values[other][focus] -= 2700
    failures = [
        c for c, column in enumerate(zip(*values, strict=True)) if sum(column[:-1]) != column[-1]
    ]
    broken = case == "bad_total" or (case == "changed" and second)
    require(failures == ([focus] if broken else []), "Unexpected imbalance")

    columns = [2, 3, 0, 1] if case == "reordered" and second else list(range(4))
    rows = [4, 3, 2, 1, 0, 5] if case == "reordered" and second else list(range(6))
    carry = case == "continued" and second
    if case == "continued":
        rows = rows[3:] if second else rows[:3]
    labels = (*LABELS[design], "Total")
    stub = 166 + design * 3
    x = [34, 34 + stub]
    for w in (119, 125, 123, 118):
        x.append(x[-1] + w)
    pitch = 29 + design % 3
    y0 = 122
    y = y0
    bounds = []
    amounts = []

    def put(text, left, top, right, bottom, align, face=font, size=11):
        w = stringWidth(text, face, size)
        require(w + 10 < right - left, f"Insufficient width {text}")
        mid = (left + right - w) / 2
        origin = {"left": left + 5, "right": right - w - 5, "middle": mid}[align]
        pdf.setFont(face, size)
        pdf.drawString(origin, HEIGHT - (top + bottom) / 2 - 0.32 * size, text)
        bounds.append(([left, top, right, bottom], text))

    def rule(start, end, width=0.6):
        pdf.setLineWidth(width)
        pdf.line(start[0], HEIGHT - start[1], end[0], HEIGHT - end[1])

    unit = "USD in thousands" if scaled else "USD"
    put(issuer, x[0], 8, x[-1], 38, "left", "Helvetica-Bold", 16)
    put(title + (" (continued)" if carry else ""), x[0], 39, x[-1], 70, "left", font, 14)
    put(unit, x[0], 70, x[-1], 95, "left", font, 10)
    if lines != "open":
        rule((x[0], y), (x[-1], y))
    if tiered and not carry:
        for j in (0, 2):
            put(periods[columns[j]][0], x[j + 1], y, x[j + 3], y + pitch, "middle")
        y += pitch
        if lines != "open":
            rule((x[1], y), (x[-1], y))
    if not carry:
        put("Category", x[0], y, x[1], y + pitch, "left")
        for j, c in enumerate(columns):
            put(periods[c][-1], x[j + 1], y, x[j + 2], y + pitch, "middle")
        y += pitch
        if lines != "open":
            rule((x[0], y), (x[-1], y))
    for r in rows:
        if r == 5 and lines == "horizontal":
            rule((x[0], y), (x[-1], y))
        put(labels[r], x[0], y, x[1], y + pitch, "left")
        for j, c in enumerate(columns):
            printed, decimal = amount(values[r][c], scaled, design % 2 == 0)
            put(printed, x[j + 1], y, x[j + 2], y + pitch, "right")
            amounts.append(
                dict(
                    pos=[page, r, c],
                    label=labels[r],
                    path=periods[c],
                    box=bounds[-1][0],
                    printed=printed,
                    decimal=decimal,
                    revised=(r, c) in revised,
                )
            )
        y += pitch
        if lines == "grid":
            rule((x[0], y), (x[-1], y))
    if lines == "grid":
        for j, left in enumerate(x):
            shift = pitch if tiered and not carry and j in (2, 4) else 0
            rule((left, y0 + shift), (left, y))
    elif lines == "horizontal":
        rule((x[0], y), (x[-1], y))
    pdf.showPage()
    return dict(issuer=issuer, unit=unit, failures=failures, amounts=amounts), bounds


def verify(page, bounds):
    """Independent text and position check on the PDF actually written."""
    slots = defaultdict(Counter)
    for a, b, c, d, token, *_ in page.get_text("words"):
        x, y = (a + c) / 2, (b + d) / 2
        ids = [i for i, ((left, t, r, m), _) in enumerate(bounds) if left <= x < r and t <= y < m]
        require(len(ids) == 1, "Unlocalized source word")
        slots[ids[0]][token] += 1
    for i, (_, text) in enumerate(bounds):
        require(slots[i] == Counter(text.split()), "Printed word mismatch")


def document(design, case):
    buf = io.BytesIO()
    pdf = Canvas(buf, pagesize=(WIDTH, HEIGHT), invariant=True, pageCompression=0)
    count = 1 if case in ("single", "bad_total") else 2
    pages, boxes = zip(*(draw(pdf, design, case, p + 1) for p in range(count)), strict=True)
    pdf.save()
    data = buf.getvalue()
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        require(not doc.is_repaired and len(doc) == count, "Invalid PDF")
        for p, labels in zip(doc, boxes, strict=True):
            verify(p, labels)
    facts = [a for p in pages for a in p["amounts"]]
    require(len(facts) == (24 if count == 1 or case == "continued" else 48), "Bad count")
    require(
        sum(x["revised"] for x in facts)
        == {"changed": 1, "offset": 2, "bad_total": 1}.get(case, 0),
        "Bad intervention",
    )
    return data, dict(
        case=case,
        design=design,
        format=("tiered" if DESIGNS[design][-1] else "flat") + "_" + DESIGNS[design][-2],
        pages=pages,
        source_blake3=blake3(data).hexdigest(),
    )


def generate(folder):
    root = folder / "pdfs"
    root.mkdir(parents=True)
    manifest = {}
    for i in range(len(DESIGNS)):
        for case in CASES:
            data, entry = document(i, case)
            name = "s" + digest(data)[:15]
            require(name not in manifest, "Duplicate document")
            manifest[name] = entry
            (root / (name + ".pdf")).write_bytes(data)
    encoded = (json.dumps(manifest, sort_keys=True, indent=2) + "\n").encode()
    (folder / "key.json").write_bytes(encoded)
    print(digest(encoded))


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
