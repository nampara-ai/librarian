"""Independent crossed text/paint challenge. No parser dependencies."""

import argparse
import json
from collections import Counter
from hashlib import sha256
from pathlib import Path

import pymupdf
import reportlab
from reportlab.pdfbase.pdfmetrics import registerFont, stringWidth
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen.canvas import Canvas

for weight, file in (("", "Vera.ttf"), ("-Bold", "VeraBd.ttf")):
    registerFont(TTFont("Vera" + weight, str(Path(reportlab.__file__).parent / "fonts" / file)))

PAINTS = (
    "segments",
    "stroke_group",
    "cell_boxes",
    "bars",
    "bar_group",
    "short_caps",
    "stripe",
    "reverse",
)
POSITIVE = (
    "simple",
    "period",
    "asymmetric",
    "third_tier",
    "gaps",
    "sparse",
    "wrapped",
    "subtotal",
    "negative",
    "dense",
    "notes",
    "open",
    "stacked",
    "caption_break",
    "mixed",
    "panels",
)
NEGATIVE = ("flow", "framed", "checks", "items")
TITLES = (
    "Stores",
    "Sales",
    "Hosting",
    "Legal",
    "Events",
    "Travel",
    "Insurance",
    "Supplies",
    "Power",
    "Licensing",
    "Transit",
    "Packaging",
    "Cold storage",
    "Deposits",
    "Repairs",
)
LONG = (
    "Incoming service\ncollections",
    "Rental and\nsubscription fees",
    "Contingency\nreserve",
    "Prior claims\nsettled",
    "Fees paid to\nservice agents",
)
SPOT = ("North", "West", "Central", "South", "Island", "Coast")
SIGNS = ("-", "(", "(", "-")


def sha(data):
    return sha256(data).hexdigest()


def canonical(value):
    return " ".join(value.split())


def cents(total):
    return f"{'-' if total < 0 else ''}{abs(total) // 100}.{abs(total) % 100:02d}"


def appearance(total, number):
    value = f"{abs(total) // 100:,}.{abs(total) % 100:02d}"
    if total >= 0:
        return value
    return f"({value})" if SIGNS[number % 4] == "(" else f"-{value}"


def boundaries(start, widths):
    points = [start]
    for w in widths:
        points.append(points[-1] + w)
    return points


class Form:
    def __init__(self, case):
        self.w = 994 if case in ("panels", "dense", "third_tier", "mixed") else 756
        self.h = 862
        self.case = case
        self.cells = []
        self.tables = []
        self.frames = []
        self.free = []

    def comment(self, x, y, text, bold=False):
        self.free.append((x, y, text, bold))

    def draw_table(self, idx, x, y, width, rows, n, levels=2):
        case = self.case
        two = case == "panels"
        stub = 111 if two else 165
        spare = width - stub
        sizes = [100 + ((k + idx) % 3 - 1) * 9 for k in range(n)]
        widths = [stub] + [spare * v / sum(sizes) for v in sizes]
        heights = [28, 25, 23][:levels] + [
            85
            if case == "gaps" and i in (2, 4)
            else 36
            if case in ("wrapped", "mixed", "notes") and i % 3 != 1
            else 21
            if case == "dense"
            else 25
            for i in range(rows)
        ]
        xs, ys = boundaries(x, widths), boundaries(y, heights)
        box = [x, y, xs[-1], ys[-1]]
        self.tables.append({"box": box, "rows": len(heights), "cols": len(widths), "depth": levels})

        def add(r, c, text, rs=1, cs=1, **attrs):
            ordinal = len(self.cells)
            self.cells.append(
                {
                    "t": idx,
                    "r": r,
                    "c": c,
                    "rs": rs,
                    "cs": cs,
                    "box": [xs[c], ys[r], xs[c + cs], ys[r + rs]],
                    "text": text,
                    **attrs,
                }
            )
            return ordinal

        add(0, 0, ["Account", "Service"][idx], rs=levels)
        ancestry = [[] for _ in range(n)]
        if levels == 3:
            for j, group in enumerate(("Actual", "Plan")):
                ref = add(0, j * 4 + 1, group, cs=4)
                for seq in ancestry[j * 4 : j * 4 + 4]:
                    seq.append(ref)
        if levels >= 2:
            groups = [2, 3, 2] if case == "asymmetric" else [2] * (n // 2)
            col = 0
            for k, step in enumerate(groups):
                title = SPOT[k % 2 if levels == 3 else k + idx * 2]
                if case == "sparse" and k == 1:
                    add(levels - 2, col + 1, "", cs=step)
                    col += step
                    continue
                ref = add(levels - 2, col + 1, title, cs=step)
                for seq in ancestry[col : col + step]:
                    seq.append(ref)
                col += step
        parents = Counter()
        for col in range(n):
            key = tuple(ancestry[col])
            sub = parents[key]
            parents[key] += 1
            header = str(2026 - sub - idx) if case != "period" else ["Jan", "Feb"][sub]
            ancestry[col].append(add(levels - 1, col + 1, header))
        sums = [0] * n
        group = [0] * n
        for i in range(rows):
            r = i + levels
            total = case in ("subtotal", "mixed") and i in (3, rows - 1)
            text = TITLES[(i + idx * 3) % len(TITLES)]
            if case in ("wrapped", "mixed", "notes") and i % 3 != 1:
                text = LONG[(i + idx) % len(LONG)]
            if total:
                text = "Subtotal" if i == 3 else "Total"
            if case == "dense" and i in (7, 13):
                text = "Legal"
            label = add(r, 0, text, subtotal=total)
            for k in range(n):
                if case in ("sparse", "mixed") and not total and (i * 2 + k) % 5 in (1, 3, 4):
                    add(r, k + 1, "" if (i + k) % 2 else "-")
                    continue
                v = 47263 + (i * 40913 + k * 11839 + idx * 7172) % 199317
                if (i + k * 2) % 4 in ((0, 1) if case == "negative" else (1,)):
                    v = -v
                if case in ("negative", "dense") and (i + k) % 3 == 0:
                    v = -4250
                if case == "notes":
                    v = 74750 if i % 2 else -12805
                if total:
                    v = group[k] if i == 3 else sums[k]
                else:
                    sums[k] += v
                    group[k] += v
                add(
                    r,
                    k + 1,
                    appearance(v, i + k),
                    label=label,
                    heads=ancestry[k],
                    decimal=cents(v),
                    subtotal=total,
                )
        return ys[-1]

    def compose(self):
        name = self.case
        self.comment(46, 42, "Operating statement", True)
        self.comment(46, 59, "Amounts in local currency. Parentheses indicate a credit.")
        if name in NEGATIVE:
            self.frames.append([38, 22, 663, 73])
            for j in range(5):
                x, y = 52, 94 + j * 122
                if name in ("framed", "checks"):
                    self.frames.append([x, y, 635, y + 94])
                if name == "checks":
                    for i, w in enumerate(
                        (
                            "I reviewed the account for the current quarter.",
                            "I checked the dates printed on the source.",
                            "I sent the corrected sheet to the supervisor.",
                        )
                    ):
                        t = y + 15 + i * 25
                        self.frames.append([x + 14, t, x + 24, t + 10])
                        self.comment(x + 34, t + 9, w)
                else:
                    if name == "items":
                        self.comment(x + 11, y + 16, f"{j + 1}. Cost center {2904 + j}", True)
                    else:
                        self.comment(
                            x + 11,
                            y + 16,
                            ("Scope", "Records", "Timing", "Corrections", "Review")[j],
                            True,
                        )
                    for k, w in enumerate(
                        (
                            f"During {2018 + j} the transfer was reviewed by the audit team in the central office.",
                            f"The supporting evidence includes {j + 2} deposits and a credit of ({63 + j}.20) applied to the invoice.",
                            "Signed receipts must accompany the final report.",
                        )
                    ):
                        self.comment(x + 11, y + 35 + k * 16, w)
            return self
        if name in ("stacked", "caption_break"):
            bottom = self.draw_table(0, 42, 86, self.w - 84, 5, 4)
            if name == "caption_break":
                self.comment(43, bottom + 26, "Schedule of additional commitments", True)
            self.draw_table(
                1, 42, bottom + (41 if name == "caption_break" else 19), self.w - 84, 6, 4
            )
        elif name == "panels":
            width = (self.w - 120) / 2
            self.draw_table(0, 42, 91, width, 9, 4)
            self.draw_table(1, self.w - width - 42, 91, width, 9, 4)
        else:
            n = {"asymmetric": 7, "third_tier": 8, "dense": 8, "mixed": 8, "simple": 4}.get(name, 6)
            levels = 3 if name in ("third_tier", "mixed") else 1 if name == "simple" else 2
            r = 16 if name == "dense" else 10 if name == "mixed" else 9
            base = self.draw_table(0, 43, 90, self.w - 86, r, n, levels)
            if name == "notes":
                self.comment(
                    43,
                    base + 27,
                    "Figures include the quarterly adjustment to service charges.",
                    True,
                )
                self.comment(
                    43,
                    base + 44,
                    "Two fees of 398.23 were reversed in June. Insurance is reported twice each year.",
                )
        return self

    def rules(self, canvas, paint):
        w = 0.74
        canvas.setFillGray(0.18)
        canvas.setStrokeGray(0.18)
        canvas.setLineWidth(w)
        segments = set()
        boxes = [c["box"] for c in self.cells] + self.frames

        def rectangle(p, b):
            x, y, r, bt = b
            p.rect(x, self.h - bt, r - x, bt - y)

        if paint == "stripe":
            canvas.setFillGray(0.945)
            for frame in self.frames[:1]:
                p = canvas.beginPath()
                rectangle(p, frame)
                canvas.drawPath(p, stroke=0, fill=1)
            for cell in self.cells:
                if cell["r"] % 2 == 0:
                    p = canvas.beginPath()
                    rectangle(p, cell["box"])
                    canvas.drawPath(p, stroke=0, fill=1)
            canvas.setFillGray(0.18)
        for box in boxes:
            x, y, r, bt = box
            if paint == "cell_boxes" and self.case == "open":
                for h in (y, bt):
                    p = canvas.beginPath()
                    p.rect(x, self.h - h - w / 2, r - x, w)
                    canvas.drawPath(p, stroke=0, fill=1)
                continue
            if paint == "cell_boxes":
                p = canvas.beginPath()
                rectangle(p, box)
                canvas.drawPath(p, stroke=1, fill=0)
                continue
            segments.update([(x, y, r, y), (x, bt, r, bt)])
            if self.case != "open":
                segments.update([(x, y, x, bt), (r, y, r, bt)])
        path = canvas.beginPath()
        grouped = paint in ("stroke_group", "bar_group")
        bars = paint in ("bars", "bar_group")
        for x, y, r, bt in sorted(segments, reverse=(paint == "reverse")):
            trim = 1.65 if paint == "short_caps" else 0
            if bars:
                if r == x:
                    path.rect(x - w / 2, self.h - bt, w, bt - y)
                else:
                    path.rect(x, self.h - y - w / 2, r - x, w)
            else:
                dx, dy = (trim, 0) if y == bt else (0, trim)
                path.moveTo(x + dx, self.h - y - dy)
                path.lineTo(r - dx, self.h - bt + dy)
            if not grouped:
                canvas.drawPath(path, stroke=int(not bars), fill=int(bars), fillMode=1)
                path = canvas.beginPath()
        if grouped:
            canvas.drawPath(path, stroke=int(not bars), fill=int(bars), fillMode=1)

    def render(self, paint, file):
        canvas = Canvas(str(file), pagesize=(self.w, self.h), invariant=1, pageCompression=0)
        if paint != "reverse":
            self.rules(canvas, paint)
        canvas.setFillGray(0)
        family = "Helvetica" if self.case in ("period", "subtotal", "dense", "flow") else "Vera"
        for x, y, text, bold in self.free:
            canvas.setFont(family + "-Bold" if bold else family, 11 if bold else 10)
            canvas.drawString(x, self.h - y, text)
        for c in self.cells:
            left, top, right, bottom = c["box"]
            header = c["r"] < self.tables[c["t"]]["depth"]
            font = family + "-Bold" if header or c.get("subtotal") else family
            size = 8.6
            canvas.setFont(font, size)
            lines = c["text"].split("\n")
            for i, text in enumerate(lines):
                if stringWidth(text, font, size) > right - left - 10:
                    raise ValueError("Cell overrun")
                y = self.h - (top + bottom) / 2 - 3.3 + (len(lines) - 1 - 2 * i) * 5.7
                if header:
                    canvas.drawCentredString((left + right) / 2, y, text)
                elif c["c"]:
                    canvas.drawRightString(right - 6, y, text)
                else:
                    canvas.drawString(left + 6, y, text)
        if paint == "reverse":
            self.rules(canvas, paint)
        canvas.showPage()
        canvas.save()
        self.validate(file)

    def validate(self, file):
        with pymupdf.open(file) as doc:
            extracted = doc[0].get_text("words", sort=False)
        words = {i: [] for i in range(len(self.cells))}
        for x, y, r, bt, w, *_ in extracted:
            hits = [
                k for k, c in enumerate(self.cells) if within(c["box"], (x + r) / 2, (y + bt) / 2)
            ]
            if len(hits) > 1:
                raise ValueError("Ambiguous source assignment")
            if hits:
                words[hits[0]].append(w)
        for k, c in enumerate(self.cells):
            if canonical(c["text"]) != " ".join(words[k]):
                raise ValueError(f"Source disagrees with reference for {self.case} {k}")


def within(box, x, y):
    return box[0] <= x < box[2] and box[1] <= y < box[3]


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    designs = {}
    pages = {}
    for i, case in enumerate(POSITIVE + NEGATIVE):
        form = Form(case).compose()
        designs[case] = {"tables": form.tables, "cells": form.cells}
        for j, paint in enumerate(PAINTS):
            key = f"case{(i * len(PAINTS) + j) * 97 % 160:03d}"
            file = folder / (key + ".pdf")
            form.render(paint, file)
            pages[key] = {"case": case, "paint": paint, "pdf": sha(file.read_bytes())}
    if len({v["pdf"] for v in pages.values()}) != len(PAINTS) * (len(POSITIVE) + len(NEGATIVE)):
        raise ValueError("Expected distinct PDF encodings")
    raw = json.dumps(
        {"designs": designs, "pages": pages}, sort_keys=True, separators=(",", ":")
    ).encode()
    (root / "truth.json").write_bytes(raw)
    return sha(raw)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    print(generate(parser.parse_args().work))
