"""Create matched statement pairs with fixed glyphs and variable printed boundaries."""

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

DESIGNS = (
    (
        "Quay Services",
        "Facility adjustments",
        "Helvetica",
        10,
        98,
        ("Quay", "Road", "Air"),
        ("Gross", "Net", "Tax"),
        (
            "Slip rentals",
            "Ramp rentals",
            "Air permits",
            "Dispatch fees",
            "Dispatch costs",
            "Loading",
            "Reservations",
            "Tow charges",
        ),
    ),
    (
        "Driftwood Group",
        "Returns and allowances",
        "Times-Roman",
        11,
        107,
        ("Home", "South", "West"),
        ("Sales", "Cost", "Fee"),
        (
            "Cloth",
            "Credit notes",
            "Prints",
            "Checks",
            "Freight in",
            "Freight out",
            "Paper stock",
            "Sundries",
        ),
    ),
)
CASES = ("baseline", "raised", "lowered", "parent")
RULES = ("grid", "rails")
SIDES = ("first", "second")


def render(i, rule, case, side):
    org, title, face, size, pitch, parents, leaves, stubs = DESIGNS[i]
    stub = 152
    x = [stub + j * pitch for j in range(7)]
    money = x[:]
    # The body dividers of each pair move around a stationary mark.
    sense = 1 if side == "first" else -1
    if case != "parent":
        for j in (1, 3, 5):
            money[j] += sense * (8 + i)
    cuts = (0, 2, 4, 6)
    if case == "parent":
        cuts = (0, 2, 5, 6) if side == "first" else (0, 3, 4, 6)
    top, h = 78, 30
    y = top + 2 * h
    bottom = y + len(stubs) * h
    height = bottom + 54
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(x[-1] + 22, height), invariant=True, pageCompression=0)
    pdf.setFont(face, size)
    pdf.setLineWidth(0.75 if rule == "grid" else 0.55)
    boxes = []
    amounts = []
    empty = []

    def line(x0, y0, x1, y1):
        pdf.line(x0, height - y0, x1, height - y1)

    def width(s):
        return stringWidth(s, face, size)

    def write(a, b, c, d, s, pos=None, down=0):
        left = pos if pos is not None else (a + c - width(s)) / 2
        require(a < left and left + width(s) < c, "Overflow")
        pdf.drawString(left, height - (b + d) / 2 - size * 0.32 - down, s)

    def heading(a, b, c, d, s, pos=None):
        write(a, b, c, d, s, pos)
        boxes.append(([a, b, c, d], s))

    heading(20, 5, x[-1], 27, org, 25)
    heading(20, 27, x[-1], 49, title + " in US dollars", 25)
    heading(20, 49, x[-1], 71, "Comparative schedule for fiscal 2025", 25)
    heading(20, top, stub, y, "Account", 25)
    paths = []
    for k, parent in enumerate(parents):
        a, c = x[cuts[k]], x[cuts[k + 1]]
        # Fixed text sits in the intersection of both possible parent cells.
        center = stub + ((1.25, 3.5, 5.25)[k] if case == "parent" else 2 * k + 1) * pitch
        heading(a, top, c, top + h, parent, center - width(parent) / 2)
    for k, parent in enumerate(parents):
        for j in range(cuts[k], cuts[k + 1]):
            label = leaves[j % 3] if case == "parent" else leaves[j % 2]
            center = (x[j] + x[j + 1]) / 2
            heading(money[j], top + h, money[j + 1], y, label, center - width(label) / 2)
            paths.append([parent, label])
    require(len({tuple(q) for q in paths}) == 6, "Nonunique column")
    for j, a in enumerate(money):
        line(a, top if j in cuts else top + h, a, bottom)
    line(20, top, 20, bottom)
    line(stub, top + h, x[-1], top + h)
    for t in [top, y, bottom]:
        line(20, t, x[-1], t)
    for r, stubtext in enumerate(stubs):
        b = y + r * h
        if r and rule == "grid":
            line(20, b, x[-1], b)
        heading(20, b, stub, b + h, stubtext, 25)
        for pair in range(3):
            seam = x[2 * pair + 1]
            pattern = (3 * r + pair + 2 * i) % 9
            # The first and last rows always have full coverage.
            if r in (0, len(stubs) - 1):
                pattern = pair
            left_missing = pattern in (4, 5)
            right_missing = pattern in (3, 6)
            shared = case != "parent" and pattern <= 4
            for j in (0, 1):
                col = 2 * pair + j
                a, c = money[col], money[col + 1]
                box = [a, b, c, b + h]
                missing = (left_missing, right_missing)[j]
                own = shared and (side == "first") == (j == 0)
                minus = own or (case == "parent" and (r + col) % 3 == 1)
                marks = []
                if own:
                    down = {"baseline": 0, "raised": -0.48, "lowered": 0.48}[case] * size
                    marks.append((seam - width("-") / 2, "-", down))
                if not missing:
                    # Deliberately colliding magnitudes in every third pair.
                    idx = 0 if r % 3 == 0 else j
                    code = digest(f"switch/{i}/{r}/{pair}/{idx}".encode())
                    cents = 2400 + int(code[:8], 16) % 847300
                    digits = f"{cents // 100:,}.{cents % 100:02d}"
                    body = digits
                    if case == "parent" and minus:
                        body = "(" + body + ")"
                    left = seam - 25 - width(body) if j == 0 else seam + 25
                    if r in (0, 4, 7):
                        marks.append((left - width("$") - 6, "$", 0))
                    marks.append((left, body, 0))
                elif not shared and (r + col) % 2 == 0:
                    marks.append(((x[col] + x[col + 1] - width("-")) / 2, "-", 0))
                marks.sort()
                last = a
                for start, s, down in marks:
                    require(start > last, "Overlapping marks")
                    write(a, b, c, b + h, s, start, down)
                    last = start + width(s)
                boxes.append((box, " ".join(z[1] for z in marks)))
                common = dict(label=stubtext, path=paths[col], box=box, pos=[1, r, col])
                if missing:
                    empty.append(dict(**common, marker=bool(marks)))
                else:
                    amounts.append(
                        dict(
                            **common,
                            negative=minus,
                            decimal=("-" if minus else "") + digits.replace(",", ""),
                            printed="".join(z[1] for z in marks),
                        )
                    )
    heading(
        20,
        bottom + 4,
        x[-1],
        bottom + 27,
        "Use printed borders. A bare dash means unavailable. A leading or trailing minus or parentheses denote a credit.",
        25,
    )
    heading(20, bottom + 27, x[-1], bottom + 49, "Office copy   Page 1", 25)
    pdf.showPage()
    pdf.save()
    data = stream.getvalue()
    with pymupdf.open(stream=data, filetype="pdf") as doc:
        require(len(doc) == 1 and not doc.is_repaired, "Invalid statement")
        verify(doc[0], boxes)
    return data, dict(
        case=case,
        rule=rule,
        design=org,
        side=side,
        source_blake3=blake3(data).hexdigest(),
        pages=[dict(amounts=amounts, empty=empty)],
    )


def make(root):
    out = root / "pdfs"
    out.mkdir(parents=True)
    key = {}
    for i, rule, case, side in product(range(len(DESIGNS)), RULES, CASES, SIDES):
        data, entry = render(i, rule, case, side)
        name = "w" + digest(data)[:17]
        require(name not in key, "Duplicate")
        key[name] = entry
        (out / (name + ".pdf")).write_bytes(data)
    raw = (json.dumps(key, indent=2, sort_keys=True) + "\n").encode()
    (root / "key.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
