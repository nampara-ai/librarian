"""Signed posting controls with matched digit positions and explicit placeholder addresses."""

import io
import json
import sys
from pathlib import Path

import pymupdf
from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_blind.make import digest, require, verify  # noqa: E402

TYPES = (
    (
        "Mica Brokerage",
        "Branch settlements",
        "Courier",
        ("York", "Dover", "Salem"),
        (
            "Commissions",
            "Chargebacks",
            "Clearing",
            "Interest",
            "Dividends",
            "Transfers",
            "Adjustments",
        ),
    ),
    (
        "Clear Creek Public Works",
        "Fleet activity",
        "Helvetica",
        ("East", "West", "Central", "Field"),
        ("Tractors", "Trailers", "Snowplows", "Graders", "Sweepers", "Pavers", "Vans"),
    ),
    (
        "Huron Orchard Market",
        "Merchant postings",
        "Times-Roman",
        ("Mon", "Tue", "Wed", "Thu", "Fri"),
        ("Produce", "Bakery", "Seafood", "Dairy", "Frozen", "Pantry", "Counter"),
    ),
)
RULES = ("full", "partial", "open")
SIGNS = (
    "leading",
    "leading_split",
    "trailing",
    "trailing_split",
    "brackets",
    "brackets_split",
    "positive_dashes",
    "positive_dense",
)
W, H = 854, 445


def build(index, rule, style):
    issuer, topic, font, heads, stubs = TYPES[index]
    source = io.BytesIO()
    pdf = Canvas(source, pagesize=(W, H), invariant=True, pageCompression=0)
    x = [26, 205]
    for width in ((143, 175, 151), (146, 120, 151, 128), (117, 135, 111, 136, 113))[index]:
        x.append(x[-1] + width)
    lines = []
    amounts = []
    empty = []
    size = (10, 11, 10)[index]
    pitch = 28 + index * 5
    y0 = 103

    def word(text, left, top, right, height, origin=None, face=font, points=size):
        width = stringWidth(text, face, points)
        pos = left + 5 if origin is None else origin
        require(left < pos and pos + width < right, "Out of bounds")
        pdf.setFont(face, points)
        pdf.drawString(pos, H - top - height / 2 - points * 0.32, text)

    def item(text, left, top, right, height, origin=None, face=font, points=size):
        word(text, left, top, right, height, origin, face, points)
        lines.append(([left, top, right, top + height], text))

    item(issuer, x[0], 5, x[-1], 32, face="Helvetica-Bold", points=14)
    item(topic, x[0], 38, x[-1], 26, points=13)
    item("US dollars", x[0], 68, x[-1], 20)
    item("Account", x[0], y0, x[1], pitch)
    for j, name in enumerate(heads):
        origin = (x[j + 1] + x[j + 2] - stringWidth(name, font, size)) / 2
        item(name, x[j + 1], y0, x[j + 2], pitch, origin)
    for r, label in enumerate(stubs):
        y = y0 + pitch * (r + 1)
        item(label, x[0], y, x[1], pitch)
        for c, title in enumerate(heads):
            left, right = x[c + 1 : c + 3]
            box = [left, y, right, y + pitch]
            boundary = right - (19, 23, 17)[index]
            if r in (1, 2, 4, 5) and c == (r + index) % len(heads) and style != "positive_dense":
                item("-", left, y, right, pitch, boundary - 5)
                empty.append(dict(label=label, path=[title], box=box))
                continue
            cents = 21500 + int(digest(f"adjust-{index}-{r}-{c}".encode())[:8], 16) % 7350000
            whole, fraction = divmod(cents, 100)
            number = f"{whole:,}.{fraction:02d}"
            neg = not style.startswith("positive") and (
                (r + 2 * index) % len(heads) == c or (r == 4 and c == 0)
            )
            a, b = "", ""
            if neg:
                if style.startswith("brackets"):
                    a, b = "(", ")"
                elif style.startswith("trailing"):
                    b = "-"
                else:
                    a = "-"
            origin = boundary - stringWidth(number, font, size)
            dashgap = (9, 6, 11)[index]
            split = neg and style.endswith("_split")
            if split:
                if a:
                    word(a, left, y, right, pitch, origin - stringWidth(a, font, size) - dashgap)
                word(number, left, y, right, pitch, origin)
                if b:
                    word(b, left, y, right, pitch, boundary + dashgap)
            else:
                word(a + number + b, left, y, right, pitch, origin - stringWidth(a, font, size))
            lines.append(
                (box, " ".join(t for t in (a, number, b) if t) if split else a + number + b)
            )
            amounts.append(
                dict(
                    pos=[1, r, c],
                    label=label,
                    path=[title],
                    box=box,
                    printed=a + number + b,
                    decimal=("-" if neg else "") + number.replace(",", ""),
                    negative=neg,
                )
            )
    end = y0 + 8 * pitch
    require(end < H - 15, "Height")
    pdf.setLineWidth(0.7)
    if rule == "full":
        for col in x:
            pdf.line(col, H - y0, col, H - end)
        for i in range(9):
            pdf.line(x[0], H - y0 - i * pitch, x[-1], H - y0 - i * pitch)
    elif rule == "partial":
        for i in (1, 5, 8):
            pdf.line(x[0], H - y0 - i * pitch, x[-1], H - y0 - i * pitch)
        for j in (1, len(heads)):
            pdf.line(x[j], H - y0 - pitch, x[j], H - end)
    pdf.showPage()
    pdf.save()
    data = source.getvalue()
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        verify(doc[0], lines)
    return data, dict(
        case=style,
        design=topic,
        rule=rule,
        pages=[dict(amounts=amounts, empty=empty)],
        source_blake3=blake3(data).hexdigest(),
    )


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i in range(len(TYPES)):
        for rule in RULES:
            for case in SIGNS:
                payload, truth = build(i, rule, case)
                stem = "z" + digest(payload)[:15]
                require(stem not in key, "Duplicate source")
                key[stem] = truth
                (folder / (stem + ".pdf")).write_bytes(payload)
    raw = (json.dumps(key, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
