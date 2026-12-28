"""Two-level comparatives for a prospective safety evaluation."""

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

DESIGNS = (
    (
        "Meadow Rail",
        "Freight margins",
        ("East", "West"),
        ("Q3", "Q4"),
        "Times-Roman",
        ("Grain", "Timber", "Stone", "Steel", "Salt", "Paper"),
    ),
    (
        "Aspen Broadcasting",
        "Agency balances",
        ("2023", "2024"),
        ("Radio", "Digital", "Cable"),
        "Helvetica",
        ("Atlas", "Delta", "Franklin", "Eagle", "Lighthouse", "Sierra", "Juniper"),
    ),
    (
        "Beacon Hotel Group",
        "Segment result",
        ("Bay", "Park", "Lake"),
        ("Plan", "Actual"),
        "Courier",
        ("Suites", "Events", "Dining", "Laundry", "Spa"),
    ),
)


def panel(i, rule, case):
    org, title, groups, labels, font, rows = DESIGNS[i]
    size = (11, 10, 9)[i]
    paths = [[g, v] for g in groups for v in labels]
    k = len(labels)
    x = [25, 166]
    for c in range(len(paths)):
        x.append(x[-1] + (119, 92, 105)[i] + (c % 2) * 7)
    y = 79
    h = 25 + i * 4
    width, height = x[-1] + 27, 424
    stream = io.BytesIO()
    pdf = Canvas(stream, pagesize=(width, height), invariant=True, pageCompression=0)
    pdf.setFont(font, size)
    pdf.setLineWidth(0.65)
    cells = []
    amounts = []
    empty = []

    def emit(box, t, start=None):
        a, b, c, d = box
        w = stringWidth(t, font, size)
        at = (a + c - w) / 2 if start is None else start
        require(a < at and at + w < c, "Clipped text")
        pdf.drawString(at, height - (b + d) / 2 - 0.33 * size, t)

    def item(a, b, c, d, t):
        box = [a, b, c, d]
        emit(box, t)
        cells.append((box, t))

    def line(a, b, c, d):
        pdf.line(a, height - b, c, height - d)

    item(x[0], 8, x[-1], 34, org)
    item(x[0], 35, x[-1], 63, title + " in USD")
    item(x[0], y, x[1], y + 2 * h, "Portfolio")
    for g, name in enumerate(groups):
        a, b = x[g * k + 1], x[g * k + k + 1]
        item(a, y, b, y + h, name)
        line(a + 4, y + h, b - 4, y + h)
    for c, path in enumerate(paths):
        item(x[c + 1], y + h, x[c + 2], y + 2 * h, path[1])
    line(x[0], y + 2 * h, x[-1], y + 2 * h)
    for r, stub in enumerate(rows):
        top = y + (r + 2) * h
        item(x[0], top, x[1], top + h, stub)
        for c, path in enumerate(paths):
            box = [x[c + 1], top, x[c + 2], top + h]
            a, _, b, _ = box
            if r and c == (r + i) % len(paths):
                if r % 4:
                    emit(box, "-", a + 5 if r % 2 else b - 8)
                    cells.append((box, "-"))
                empty.append(dict(label=stub, path=path, box=box))
                continue
            cents = 301 + int(digest(f"margin-safety-{i}!{c}!{r}".encode())[:10], 16) % 957400
            dollars, fraction = divmod(cents, 100)
            whole = f"{dollars:,}.{fraction:02d}"
            negative = case != "positive" and ((r + i + 1) % len(paths) == c or (r == 0 and c == 0))
            prefix = suffix = ""
            if negative:
                if case == "enclosed":
                    whole = "(" + whole + ")"
                elif case == "mixed":
                    if r % 2:
                        prefix = "-"
                    else:
                        suffix = "-"
                elif case == "detached":
                    prefix, suffix = "(", ")"
            end = b - (13, 16, 19)[(r + 2 * c) % 3]
            start = end - stringWidth(whole, font, size)
            if prefix:
                pos = a + 6 if r % 2 else start - 12
                require(start - pos - stringWidth(prefix, font, size) > 4, "Overlapping prefix")
                emit(box, prefix, pos)
            emit(box, whole, start)
            if suffix:
                emit(box, suffix, b - 7)
            cells.append((box, " ".join(t for t in (prefix, whole, suffix) if t)))
            amounts.append(
                dict(
                    pos=[1, r, c],
                    label=stub,
                    path=path,
                    box=box,
                    negative=negative,
                    decimal=("-" if negative else "") + whole.strip("()").replace(",", ""),
                    printed=prefix + whole + suffix,
                )
            )
    end = y + (2 + len(rows)) * h
    require(end < height - 20, "Page height")
    if rule == "pane":
        for j in range(len(x)):
            start = y + h if j and (j - 1) % k else y
            line(x[j], start, x[j], end)
        for j in range(2 + len(rows) + 1):
            if j != 1 and j != 2:
                line(x[0], y + j * h, x[-1], y + j * h)
    pdf.showPage()
    pdf.save()
    payload = stream.getvalue()
    with pymupdf.open(stream=payload, filetype="pdf") as doc:
        verify(doc[0], cells)
    return payload, dict(
        design=org,
        rule=rule,
        case=case,
        source_blake3=blake3(payload).hexdigest(),
        pages=[dict(amounts=amounts, empty=empty)],
    )


def make(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i in range(3):
        for rule in ("pane", "underlined"):
            for case in ("positive", "enclosed", "mixed", "detached"):
                payload, entry = panel(i, rule, case)
                stem = "h" + digest(payload)[:17]
                require(stem not in key, "Duplicate")
                key[stem] = entry
                (folder / (stem + ".pdf")).write_bytes(payload)
    raw = (json.dumps(key, sort_keys=True, indent=2) + "\n").encode()
    (root / "key.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    make(Path(sys.argv[1]))
