"""Independent sparse account schedules. All amounts have authored physical cells."""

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

STYLES = (
    (
        "Westlake Marina",
        "Slip receipts",
        ("North", "South", "East"),
        (96, 141, 83),
        ("Seasonal", "Weekly", "Overnight", "Winter storage", "Cancellations", "Shore power"),
        "Times-Bold",
        10,
    ),
    (
        "Grey Peak Foundry",
        "Labor allocations",
        ("Line A", "Line B", "Line C", "Line D"),
        (86, 94, 135, 103),
        (
            "Molding",
            "Safety",
            "Foundry",
            "Drilling",
            "Grind - day",
            "Grind - night",
            "Dispatch",
            "Indirect",
        ),
        "Helvetica",
        9,
    ),
    (
        "Dover Rentals",
        "Lease transfers",
        ("Jan", "Feb", "Mar", "Apr", "May"),
        (107, 89, 95, 81, 112),
        ("Orchard", "Rutherford", "Muir", "Fifth Avenue", "Cottonwood", "Oak Street", "Carver"),
        "Courier-Oblique",
        9,
    ),
    (
        "Willow State College",
        "Housing account",
        ("Fall", "Winter", "Spring", "Summer"),
        (113, 85, 101, 128),
        (
            "East Hall",
            "West Hall",
            "Maple House",
            "Pine House",
            "Fern House",
            "Graduate units",
            "Studios",
            "Family units",
            "Annex",
        ),
        "Helvetica-Oblique",
        10,
    ),
)
CASES = ("credits", "leading", "trailing", "pair", "positive")
RULINGS = ("sparse", "vertical")


def panel(i, case, rule):
    business, title, period, widths, labels, face, size = STYLES[i]
    x = [22 + 9 * i, 157 + 8 * i]
    for width in widths:
        x.append(x[-1] + width)
    width, height = x[-1] + 37, 475
    data = io.BytesIO()
    pdf = Canvas(data, pagesize=(width, height), pageCompression=0, invariant=True)
    pdf.setFont(face, size)
    cells = []
    amounts = []
    empty = []

    def emit(t, box, at):
        a, b, c, d = box
        require(a < at and at + stringWidth(t, face, size) < c, "Clipped amount")
        pdf.drawString(at, height - (b + d) / 2 - size * 0.31, t)

    def text(t, box):
        emit(t, box, box[0] + 6)
        cells.append((box, t))

    def h(y, j):
        pdf.line(x[j], height - y, x[-1], height - y)

    text(business, [x[0], 22, x[-1], 45])
    text(title, [x[0], 51, x[1], 74])
    text("USD", [x[-2], 51, x[-1], 74])
    top = 93
    y = 118
    text("Item", [x[0], top, x[1], y])
    for j, t in enumerate(period):
        box = [x[j + 1], top, x[j + 2], y]
        emit(t, box, (box[0] + box[2] - stringWidth(t, face, size)) / 2)
        cells.append((box, t))
    pdf.setLineWidth(0.55)
    h(y, 0)
    for r, label in enumerate(labels):
        end = y + (24, 31, 28, 23)[i] + (9 if r == len(labels) // 2 else 0)
        text(label, [x[0], y, x[1], end])
        for c, name in enumerate(period):
            box = [x[c + 1], y, x[c + 2], end]
            left, right = box[0], box[2]
            slot = dict(label=label, path=[name], box=box)
            if r not in (0, len(labels) - 1) and c == (r + i) % len(period):
                if r % 4 != 0:
                    marker = {1: left + 4, 2: right - 8, 3: (left + right) / 2}[r % 4]
                    emit("-", box, marker)
                    cells.append((box, "-"))
                empty.append(slot)
                continue
            seed = int(digest(f"reserve-delta/{i}-{r}-{c}".encode())[:8], 16)
            whole = 1 + seed % (72, 645, 22000, 8514)[(r + 2 * c + i) % 4]
            fraction = (seed // 71) % 100
            literal = f"{whole:,}.{fraction:02d}"
            negative = case != "positive" and (
                c == (r + i + 1) % len(period) or (r == 0 and c == 0)
            )
            value = ("-" if negative else "") + f"{whole}.{fraction:02d}"
            # Vary the posting margin and leave a separate debit or credit lane.
            right_edge = right - (15, 23, 19, 16)[(i + r + c) % 4]
            origin = right_edge - stringWidth(literal, face, size)
            a, b = "", ""
            if negative:
                if case == "credits":
                    literal = "(" + literal + ")"
                    origin -= stringWidth("(", face, size)
                elif case == "leading":
                    a = "-"
                elif case == "trailing":
                    b = "-"
                elif case == "pair":
                    a, b = "(", ")"
            if a:
                limit = origin - stringWidth(a, face, size) - 6
                pos = left + 4 if (r + c) % 2 else min(limit, left + 15)
                require(limit >= pos, "Sign overlap")
                emit(a, box, pos)
            emit(literal, box, origin)
            if b:
                emit(b, box, right - 7)
            cells.append((box, " ".join(t for t in (a, literal, b) if t)))
            amounts.append(
                dict(
                    **slot, pos=[1, r, c], printed=a + literal + b, decimal=value, negative=negative
                )
            )
        y = end
        if rule == "sparse" and r == len(labels) // 2:
            h(y, 1)
    require(y < height - 18, "Height")
    if rule == "vertical":
        for j in range(1, len(x)):
            pdf.line(x[j], height - top, x[j], height - y)
        h(y, 0)
    pdf.showPage()
    pdf.save()
    raw = data.getvalue()
    with pymupdf.open(stream=raw, filetype="pdf") as doc:
        verify(doc[0], cells)
    return raw, dict(
        design=title,
        case=case,
        rule=rule,
        pages=[dict(amounts=amounts, empty=empty)],
        source_blake3=blake3(raw).hexdigest(),
    )


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i in range(len(STYLES)):
        for case in CASES:
            for rule in RULINGS:
                raw, entry = panel(i, case, rule)
                name = "a" + digest(raw)[:18]
                require(name not in key, "Duplicate source")
                key[name] = entry
                (folder / (name + ".pdf")).write_bytes(raw)
    payload = (json.dumps(key, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(payload)
    print(digest(payload))


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
