"""Build a matched intervention panel for sign, blank and currency ownership."""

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

SCHEDULES = (
    (
        "Frostline Foundry",
        "Production variances",
        "Courier-Bold",
        9,
        (110, 126, 116),
        [("2026",), ("2025",), ("2024",)],
        (
            "Steel",
            "Fabrication",
            "Painting",
            "Stock",
            "Labor",
            "Overtime",
            "Transport",
            "Returns",
            "Defects",
            "Scrap",
        ),
    ),
    (
        "Larchwood Exhibitions",
        "Allocation statement",
        "Helvetica-Oblique",
        10,
        (96, 118, 100, 126),
        [
            ("Touring", "Booked"),
            ("Touring", "Paid"),
            ("Permanent", "Booked"),
            ("Permanent", "Paid"),
        ],
        (
            "Tickets",
            "Concessions",
            "Program sales",
            "Program fees",
            "Artist fees",
            "Exhibits",
            "Art handling",
            "Donations",
            "Grants",
            "Gift shop",
        ),
    ),
    (
        "Silverpine Fisheries",
        "Receivables aging",
        "Times-Italic",
        12,
        (112, 104, 116, 108, 120),
        [("Current",), ("1 to 15",), ("16 to 30",), ("31 to 60",), ("Over 60",)],
        (
            "Brook Market",
            "Tea House",
            "Hudson Kitchen",
            "Hudson Bakery",
            "Fisher Pantry",
            "Brine Bowl",
            "Moss Club",
            "Keel Hotel",
            "Anchor Hotel",
            "Dining Room",
        ),
    ),
)
CASES = ("unsigned", "inline", "raised", "lowered", "distant", "parentheses")
RULES = ("boxes", "open")


def render(i, rule, case):
    org, title, face, size, widths, paths, labels = SCHEDULES[i]
    x = [25, 164]
    for step in widths:
        x.append(x[-1] + step)
    top = 65
    n = len(paths)
    step = (29, 35, 42)[i]
    heights = [step + (r % 3) * 3 for r in range(len(labels))]
    header = 25 * len(paths[0])
    bottom = top + header + sum(heights)
    height = bottom + 72
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(x[-1] + 25, height), invariant=True, pageCompression=0)
    pdf.setLineWidth((0.45, 0.65, 0.85)[i])
    bounds = []
    labels_meta = []
    empty = []
    amounts = []

    def width(s):
        return stringWidth(s, face, size)

    def line(a, b, c, d):
        pdf.line(a, height - b, c, height - d)

    def emit(box, marks, font=face, scale=size):
        a, b, c, d = box
        end = a
        pdf.setFont(font, scale)
        for start, s, dy in marks:
            require(start > end, "Overlap")
            end = start + stringWidth(s, font, scale)
            require(end < c and abs(dy) + scale * 0.75 < (d - b) / 2, "Escaped cell")
            pdf.drawString(start, height - (b + d) * 0.5 - 0.33 * scale - dy, s)
        bounds.append((box, " ".join(t for _, t, _ in marks)))

    def label(box, s, center=True):
        a, _, c, _ = box
        emit(box, [((a + c - width(s)) / 2 if center else a + 5, s, 0)])
        labels_meta.append(dict(box=box, text=s))

    emit([25, 5, x[-1], 32], [(34, org, 0)], "Helvetica-Bold", 14)
    cap = "Fiscal years ended June 30" if i == 0 else "Reporting period 2026"
    emit([25, 32, x[-1], top], [(34, title + " in USD     " + cap, 0)], "Helvetica", 11)
    label([x[0], top, x[1], top + header], "Description", False)
    if len(paths[0]) == 2:
        for k in (0, 2):
            a, c = x[k + 1], x[k + 3]
            label([a, top, c, top + 25], paths[k][0])
            line(a + 4, top + 25, c - 4, top + 25)
    for j, path in enumerate(paths):
        label([x[j + 1], top + header - 25, x[j + 2], top + header], path[-1])
    for at in (top, top + header, bottom):
        line(x[0], at, x[-1], at)
    if rule == "boxes":
        for j, at in enumerate(x):
            lower = top + 25 if len(paths[0]) == 2 and j in (2, 4) else top
            line(at, lower, at, bottom)
    y = top + header
    for r, text in enumerate(labels):
        h = heights[r]
        if rule == "boxes" and r:
            line(x[0], y, x[-1], y)
        label([x[0], y, x[1], y + h], text, False)
        for c, path in enumerate(paths):
            a, z = x[c + 1], x[c + 2]
            box = [a, y, z, y + h]
            key = dict(pos=[1, r, c], path=path, label=text, box=box)
            if r in (1, 2, 4, 5, 7, 8) and c == (r + 2 * i) % n:
                marker = r not in (4, 8)
                empty.append(dict(**key, marker=marker))
                emit(box, [((a + z - width("-")) / 2, "-", 0)] if marker else [])
                continue
            # The numeric text and baseline do not move with the punctuation.
            seed = int(digest(f"fraction/{i}:{r}:{c}".encode())[:8], 16)
            pennies = 1000 + seed % 980000
            digits = f"{pennies // 100:,}.{pennies % 100:02d}"
            right = z - (24 if i == 2 else 21) - (r % 2) * 2
            left = right - width(digits)
            minus = case != "unsigned" and (r + c + i) % 3 == 0
            plus = case != "unsigned" and (r + c + i) % 3 == 1
            currency = r in (0, 9)
            mark = "-" if minus else "+" if plus else ""
            shift = (0.43, 0.61, 0.84)[(r + 2 * c + i) % 3] * size
            marks = []
            if case == "parentheses" and minus:
                marks.append((left - width("(") - 7, "(", -shift))
                marks.append((right + 7, ")", shift))
            elif case == "inline" and mark:
                digits = mark + digits
                left -= width(mark)
            elif case in ("raised", "lowered", "distant") and mark:
                is_front = (r + c) % 2 == 0
                if case == "distant":
                    pos = a + 6 if is_front else z - 6 - width(mark)
                    delta = shift if r % 2 else -shift
                else:
                    pos = left - width(mark) - 6 if is_front else right + 6
                    delta = -shift if case == "raised" else shift
                marks.append((pos, mark, delta))
            if currency:
                # Currency can share a lane with an elevated sign. Keep
                # every token inside the corresponding printed field.
                front = min([left] + [at for at, _, _ in marks])
                dollar = front - width("$") - 6
                if case == "distant" and dollar <= a:
                    # Reserve the left prefix for the currency.
                    marks = [
                        (left - width(m) - 7, m, d) if pos < left else (pos, m, d)
                        for pos, m, d in marks
                    ]
                    dollar = min([left] + [at for at, _, _ in marks]) - width("$") - 6
                marks.append((dollar, "$", 0))
            marks.append((left, digits, 0))
            marks.sort()
            emit(box, marks)
            amounts.append(
                dict(
                    **key,
                    decimal=("-" if minus else "") + f"{pennies // 100}.{pennies % 100:02d}",
                    negative=minus,
                    printed="".join(s for _, s, _ in marks),
                )
            )
        y += h
    emit(
        [25, y + 4, x[-1], y + 30],
        [
            (
                32,
                "A separate plus or minus applies to the value in that column. "
                "Parentheses denote a credit.",
                0,
            )
        ],
        "Helvetica",
        9,
    )
    emit(
        [25, y + 30, x[-1], y + 54],
        [
            (
                32,
                "A dash by itself indicates unavailable data. Account detail, page 1.",
                0,
            )
        ],
        "Helvetica",
        9,
    )
    pdf.showPage()
    pdf.save()
    data = stream.getvalue()
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        require(len(doc) == 1 and not doc.is_repaired, "Invalid PDF")
        verify(doc[0], bounds)
    return data, dict(
        design=org,
        case=case,
        rule=rule,
        source_blake3=blake3(data).hexdigest(),
        pages=[dict(amounts=amounts, empty=empty, labels=labels_meta)],
    )


def make(root):
    out = root / "pdfs"
    out.mkdir(parents=True)
    docs = {}
    for i, rule, case in product(range(len(SCHEDULES)), RULES, CASES):
        payload, entry = render(i, rule, case)
        name = "z" + digest(payload)[:20]
        require(name not in docs, "Duplicate PDF")
        docs[name] = entry
        (out / (name + ".pdf")).write_bytes(payload)
    key = (json.dumps(docs, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(key)
    print(digest(key))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
