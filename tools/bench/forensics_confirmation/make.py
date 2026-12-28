"""Generate independent signed schedules with controlled cross-page interventions."""

import io
import json
import sys
from pathlib import Path

from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_blind.make import digest, pymupdf, require, verify  # noqa: E402

DESIGNS = (
    (
        "Cypress Health",
        "Claims paid",
        "Times-Italic",
        "rails",
        ("Acute care", "Surgery", "Pharmacy", "Recoveries"),
        (("May 2022",), ("Jun 2022",), ("Jul 2022",)),
    ),
    (
        "New Reach Trust",
        "Grant activity",
        "Helvetica-Oblique",
        "panels",
        ("Housing", "Child care", "Retirement", "Health", "Arts", "Cancellations"),
        tuple((str(y), s) for y in (2014, 2015) for s in ("H1", "H2")),
    ),
    (
        "Landmark Mutual",
        "Premium accounts",
        "Courier-Bold",
        "bands",
        ("Ordinary", "Universal", "Term", "Industrial", "Accident", "Group", "Ceded"),
        tuple((f"FY {y}",) for y in range(2018, 2023)),
    ),
    (
        "Rock Pass Partners",
        "Distributions",
        "Helvetica-Bold",
        "dividers",
        ("Income", "Capital gains", "Withholding"),
        tuple((str(y), m) for y in (2021, 2022) for m in ("Jan", "Feb", "Mar")),
    ),
    (
        "Merit Canyon",
        "Rent roll",
        "Times-BoldItalic",
        "boxed",
        ("Offices", "Retail", "Parking", "Concessions"),
        tuple((f"Sep {y}",) for y in (2008, 2009, 2010)),
    ),
)
CASES = ("reprint", "offset", "changed", "bridge", "basis", "currency")
WIDTH, HEIGHT = 825, 540


def values(index, alternate, n, m):
    result = []
    for r in range(n):
        row = []
        for c in range(m):
            seed = digest(f"mkt-918-{index}-{alternate}-{r}-{c}".encode())
            x = 10000 + int(seed[:7], 16) % 65000
            row.append(-x if r == n - 1 else x + 24000)
        result.append(row)
    result.append([sum(v) for v in zip(*result, strict=True)])
    return result


def signed(index, v):
    absolute = f"{abs(v):,}"
    suffix = (".00", ".0", "", "", ".00")[index]
    rendered = absolute + suffix
    if v < 0:
        rendered = (
            f"({rendered})",
            "-" + rendered,
            rendered + "-",
            "-" + rendered,
            f"({rendered})",
        )[index]
    return rendered, str(v)


def page(pdf, index, case, p, num):
    issuer, topic, font, style, labels, paths = DESIGNS[index]
    n, m = len(labels), len(paths)
    end = p == num
    other = p == 2 and case in ("bridge", "basis", "currency")
    amounts = values(index, case if other else "first", n, m)
    unit = "CAD" if other and case == "currency" else "USD"
    caption = "Forecast" if other and case == "basis" else "Actual"
    if other and case == "bridge":
        issuer = DESIGNS[(index + 2) % len(DESIGNS)][0]
    focus = 1 + index % (m - 1)
    changed = set()
    if end and case in ("changed", "offset", "bridge"):
        r = n - 1 if case == "bridge" else index % n
        amounts[r][focus] += 375
        changed.add((r, focus))
        if case == "offset":
            alt = (r + 1) % n
            amounts[alt][focus] -= 375
            changed.add((alt, focus))
    errors = [
        j for j, col in enumerate(zip(*amounts, strict=True)) if j and sum(col[:-1]) != col[-1]
    ]
    require(errors == ([focus] if end and case in ("changed", "bridge") else []), "Bad sum")
    labels = (*labels, "Total")
    order = [*range(n), n]
    columns = list(range(m))
    groups = m // 2 if len(paths[0]) == 2 else 1
    if end:
        order = [*range(1, n), 0, n]
        columns = columns[groups:] + columns[:groups]
    left = 23 + index * 3
    x = [left, left + 146]
    for j in range(m):
        x.append(x[-1] + (594 // m) + (5 if j % 2 else -5))
    pitch = (27, 34, 24, 38, 32)[index]
    y = 133 + index * 6
    start = y
    cells = []
    entries = []
    missing = []

    def word(text, a, b, t, h, align="left", face=font, size=11):
        length = stringWidth(text, face, size)
        require(length + 12 < b - a, f"Overflow {text}")
        at = {"left": a + 6, "middle": (a + b - length) / 2, "right": b - length - 6}[align]
        pdf.setFont(face, size)
        pdf.drawString(at, HEIGHT - (t + h / 2 + size * 0.32), text)
        cells.append(([a, t, b, t + h], text))

    def line(a, t, b, h, width=0.65):
        pdf.setLineWidth(width)
        pdf.line(a, HEIGHT - t, b, HEIGHT - h)

    def shade(a, t, b, h):
        pdf.setFillGray(0.91)
        pdf.rect(a, HEIGHT - t - h, b - a, h, fill=1, stroke=0)
        pdf.setFillGray(0)

    word(issuer, left, x[-1], 13, 26, "middle", "Helvetica", 15)
    word(topic, left, x[-1], 41, 26, "middle", font, 16)
    word(caption, left, x[1], 81, 21, "left", "Helvetica", 11)
    word(unit, x[-2], x[-1], 81, 21, "right", "Helvetica", 11)
    if groups > 1:
        for j in (0, groups):
            a, b = x[1 + j], x[1 + j + groups]
            shade(a + 2, y, b - 2, pitch)
            word(paths[columns[j]][0], a, b, y, pitch, "middle")
        y += pitch
    word("Account", x[0], x[1], y, pitch)
    for j, c in enumerate(columns):
        word(paths[c][-1], x[j + 1], x[j + 2], y, pitch, "middle")
    y += pitch
    header_end = y
    if style != "rails":
        line(x[0], y, x[-1], y, 1.2)
    for i, r in enumerate(order):
        h = pitch + ((i + index) % 3) * 2 + (7 if r == n else 0)
        if style == "bands" and i % 2 == 1:
            shade(x[0], y, x[-1], h)
        if style == "boxed" and r == n:
            line(x[0], y, x[-1], y, 0.6)
            line(x[0], y + 3, x[-1], y + 3, 0.6)
        word(labels[r], x[0], x[1], y, h)
        for j, c in enumerate(columns):
            a, b = x[1 + j], x[2 + j]
            if c == 0 and r in (0, n):
                missing.append([a, y, b, y + h])
                text = ("n/a", "", "--", "n/a", "")[index]
                if text:
                    word(text, a, b, y, h, "right")
                continue
            text, decimal = signed(index, amounts[r][c])
            word(text, a, b, y, h, "middle" if style == "dividers" else "right")
            entries.append(
                dict(
                    pos=[p, r, c],
                    label=labels[r],
                    path=paths[c],
                    box=cells[-1][0],
                    printed=text,
                    decimal=decimal,
                    changed=(r, c) in changed,
                )
            )
        y += h
    if style == "rails":
        for a in x:
            line(a, start, a, y, 0.8)
    elif style == "panels":
        for a in (x[1], x[groups + 1], x[-1]):
            line(a, start, a, y, 1.25)
    elif style == "dividers":
        line(x[1], header_end, x[1], y, 0.9)
        line(x[groups + 1], start, x[groups + 1], y, 1.3)
    elif style == "boxed":
        for a in (x[0], x[1], x[-1]):
            line(a, start, a, y, 1.3)
        line(x[0], start, x[-1], start)
        line(x[0], y, x[-1], y)
    require(y < HEIGHT - 25, "Page overflow")
    pdf.showPage()
    return dict(
        issuer=issuer, unit=unit, basis=caption, amounts=entries, blanks=missing, broken=errors
    ), cells


def document(index, case):
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(WIDTH, HEIGHT), invariant=True, pageCompression=0)
    n = 3 if case == "bridge" else 2
    pages, bounds = zip(*(page(pdf, index, case, i + 1, n) for i in range(n)), strict=True)
    pdf.save()
    payload = stream.getvalue()
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        require(not doc.is_repaired and len(doc) == n, "Page count")
        for p, boxes in zip(doc, bounds, strict=True):
            verify(p, boxes)
    require(
        sum(f["changed"] for p in pages for f in p["amounts"])
        == {"changed": 1, "offset": 2, "bridge": 1}.get(case, 0),
        "Unexpected revision",
    )
    return payload, dict(
        case=case, design=DESIGNS[index][3], pages=pages, source_blake3=blake3(payload).hexdigest()
    )


def make(root):
    pdfs = root / "pdfs"
    pdfs.mkdir(parents=True)
    key = {}
    for i in range(len(DESIGNS)):
        for case in CASES:
            payload, entry = document(i, case)
            name = "p" + digest(payload)[:19]
            require(name not in key, "Collision")
            (pdfs / (name + ".pdf")).write_bytes(payload)
            key[name] = entry
    data = (json.dumps(key, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(data)
    print(digest(data))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
