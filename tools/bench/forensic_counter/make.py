"""Create a crossed native PDF panel with unequal parent spans and sparse signed rows."""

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
from forensics_safety.make import digest, require, verify  # noqa: E402

DESIGNS = (
    (
        "Hazel Strand Harbor",
        "Dock maintenance variance",
        (
            ("Yard", ("Actual",)),
            ("Docks", ("Plan", "Actual")),
            ("Repairs", ("Plan", "Actual", "Prior")),
        ),
        (
            "Moorings",
            "Launch ramp",
            "Lighting",
            "Concrete",
            "Signs",
            "Ice control",
            "Fuel pump",
            "Jetty",
        ),
        "Helvetica",
        10,
        (90, 102, 91, 97, 87, 94),
    ),
    (
        "Arrowroot Municipal Trust",
        "Benefit true up",
        (("Town", ("Q2", "Q3", "Q4")), ("Library", ("Q4",)), ("Transit", ("Q3", "Q4"))),
        (
            "Retirees",
            "Spouses",
            "Survivors",
            "Class A",
            "Class B",
            "Dependents",
            "Seasonal",
            "Escrow",
        ),
        "Times-Roman",
        11,
        (100, 89, 86, 107, 87, 112),
    ),
    (
        "Tern Creek Cooperative",
        "Crop inventory adjustments",
        (("Grain", ("June", "July")), ("Fruit", ("May", "June", "July")), ("Hay", ("July",))),
        (
            "East shed",
            "North barn",
            "Valley",
            "Hill silo",
            "West wing",
            "Rail cars",
            "In transit",
            "Rejected",
        ),
        "Courier",
        9,
        (88, 86, 98, 83, 94, 87),
    ),
)
RULES = ("open", "strips", "boxed")
CASES = ("positive", "inline", "loose", "paired")


def create(i, rule, case):
    issuer, title, groups, stubs, face, size, widths = DESIGNS[i]
    paths = [[parent, child] for parent, children in groups for child in children]
    edges = [20, 147]
    for width in widths:
        edges.append(edges[-1] + width)
    y, h = 73, (23, 20, 25)[i]
    bottom = y + (len(stubs) + 2) * h
    height = bottom + 55
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(edges[-1] + 20, height), invariant=True, pageCompression=0)
    pdf.setLineWidth(0.65)
    cells, amounts, empty = [], [], []

    def line(a, b, c, d):
        pdf.line(a, height - b, c, height - d)

    def emit(box, tokens, font=face, scale=size):
        a, b, c, d = box
        pdf.setFont(font, scale)
        end = a
        for pos, token in tokens:
            require(pos > end, "Overlapping tokens")
            end = pos + stringWidth(token, font, scale)
            require(end < c, "Right edge overflow")
            pdf.drawString(pos, height - (b + d) / 2 - 0.33 * scale, token)
        cells.append((box, " ".join(t for _, t in tokens)))

    def legend(a, b, c, d, text, center=True, scale=size, font=face):
        width = stringWidth(text, font, scale)
        x = (a + c - width) / 2 if center else a + 4
        emit([a, b, c, d], [(x, text)], font, scale)

    legend(edges[0], 6, edges[-1], 30, issuer, False, 14, "Helvetica-Bold")
    legend(edges[0], 30, edges[-1], 52, title + " in USD", False, 12)
    legend(edges[0], 52, edges[-1], y, "Fiscal year 2026 Prepared for internal review", False, 9)
    legend(edges[0], y, edges[1], y + 2 * h, "Account", False)
    group_edges = {0, 1}
    k = 1
    for label, children in groups:
        a = edges[k]
        k += len(children)
        group_edges.add(k)
        c = edges[k]
        legend(a, y, c, y + h, label)
        if rule == "strips":
            line(a + 3, y + h, c - 3, y + h)
    for j, path in enumerate(paths):
        legend(edges[j + 1], y + h, edges[j + 2], y + 2 * h, path[1])
    if rule == "boxed":
        for j, x in enumerate(edges):
            line(x, y if j in group_edges else y + h, x, bottom)
        for j in range(len(stubs) + 3):
            start = edges[1] if j == 1 else edges[0]
            line(start, y + j * h, edges[-1], y + j * h)
    if rule == "strips":
        line(edges[0], y + 2 * h, edges[-1], y + 2 * h)
        line(edges[0], bottom, edges[-1], bottom)
    for r, stub in enumerate(stubs):
        top = y + (r + 2) * h
        legend(edges[0], top, edges[1], top + h, stub, False)
        for c, path in enumerate(paths):
            a, b = edges[c + 1 : c + 3]
            box = [a, top, b, top + h]
            j = (c + 2 * i) % 6
            # Two complete anchors. Interior rows include edge omissions
            # and one row containing only two printed monetary amounts.
            blank = (r, j) in {(1, 1), (2, 0), (3, 5), (4, 1), (4, 3), (6, 0)}
            marker = (r, j) in {(1, 3), (2, 4), (3, 1), (4, 2), (4, 4), (5, 3), (6, 5)}
            if blank or marker:
                x = (a + 4, b - 9, (a + b) / 2)[(r + c) % 3]
                emit(box, [(x, "-")] if marker else [])
                empty.append(dict(box=box, label=stub, path=path))
                continue
            seed = digest(f"uneven/{i}/{r}/{c}".encode())
            cents = 1600 + int(seed[:10], 16) % 870000
            literal = f"{cents // 100:,}.{cents % 100:02d}"
            minus = case != "positive" and (r + j) % 4 == 1
            head = tail = ""
            body = literal
            if minus:
                if case == "inline":
                    body = "(" + literal + ")"
                elif case == "loose":
                    if r % 2:
                        tail = "-"
                    else:
                        head = "-"
                elif case == "paired":
                    head, tail = "(", ")"
            right = b - 14 - int(seed[-4:], 16) % 6
            left = right - stringWidth(body, face, size)
            parts = []
            if head:
                parts.append((a + 4 if (r + c) % 2 else left - 11, head))
            parts.append((left, body))
            if tail:
                parts.append((b - 8, tail))
            emit(box, parts)
            amounts.append(
                dict(
                    label=stub,
                    path=path,
                    box=box,
                    pos=[1, r, c],
                    printed=head + body + tail,
                    decimal=("-" if minus else "") + literal.replace(",", ""),
                    negative=minus,
                )
            )
    legend(
        edges[0],
        bottom + 6,
        edges[-1],
        bottom + 26,
        "A dash indicates an unavailable posting. A minus or parentheses denote credits.",
        False,
        9,
    )
    legend(edges[0], bottom + 26, edges[-1], bottom + 43, "Ledger extract Page 1", False, 9)
    pdf.showPage()
    pdf.save()
    payload = stream.getvalue()
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        verify(doc[0], cells)
    return payload, dict(
        design=issuer,
        rule=rule,
        case=case,
        source_blake3=blake3(payload).hexdigest(),
        pages=[dict(amounts=amounts, empty=empty)],
    )


def make(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i, rule, case in product(range(len(DESIGNS)), RULES, CASES):
        pdf, entry = create(i, rule, case)
        stem = "u" + digest(pdf)[:19]
        require(stem not in key, "Duplicate document")
        (folder / (stem + ".pdf")).write_bytes(pdf)
        key[stem] = entry
    raw = (json.dumps(key, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
