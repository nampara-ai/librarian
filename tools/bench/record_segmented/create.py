"""Direct native PDF generation for a crossed manufacturing inspection study."""

import argparse
import json
from hashlib import sha256
from itertools import product
from pathlib import Path

import pymupdf

FAMILIES = ("rails", "ticks", "bare")
FACTORS = ("top", "header", "bottom", "interior")
CONTROLS = ("memo", "checks", "boxes", "stamp", "drawing", "steps")
LABELS = (
    "Guide bushing",
    "Guide washer",
    "Lift bracket",
    "Main hub",
    "Knife edge",
    "Rocker housing",
    "Pump flange",
    "Pinion collar",
    "Shim pack",
    "Shaft sleeve",
    "Spring cap",
    "Valve plate",
    "Retaining ring",
    "Outer seal",
)
PARENTS = ("Upstream", "Midspan", "Downstream", "Transfer")
FONTS = (("tiro", "tibo"), ("helv", "hebo"), ("cour", "cobo"))
SEED = "station-inspection-12"


def sha(data):
    return sha256(data).hexdigest()


def canonical(value):
    return " ".join(value.split())


def within(box, x, y):
    return box[0] <= x < box[2] and box[1] <= y < box[3]


def random_int(*values):
    raw = json.dumps([SEED, *values], separators=(",", ":")).encode()
    return int(sha(raw)[:12], 16)


def place(page, text, x, y, font="helv", size=10, align="left"):
    width = pymupdf.get_text_length(text, fontname=font, fontsize=size)
    if align == "center":
        x -= width / 2
    if align == "right":
        x -= width
    page.insert_text((x, y), text, fontname=font, fontsize=size)


def segment(page, p1, p2):
    page.draw_line(p1, p2, color=(0.1, 0.19, 0.27), width=0.86)


def qty(family, key, i, j):
    value = random_int(family, key, i, j)
    magnitude = 1415 + value % 64193
    if (i + 3 * j) % 11 == 0:
        magnitude = 1524
    minus = value % 13 in (0, 1, 3, 6, 9, 10)
    text = f"{magnitude // 100}.{magnitude % 100:02}"
    printed = (f"({text})" if value % 2 else "-" + text) if minus else text
    return printed, "-" * minus + text


def inspection(page, family, flags, key):
    f = FAMILIES.index(family)
    rows = (8, 10, 12)[f]
    groups = (3, 2, 4)[f]
    font, bold = FONTS[f]
    n = groups * 2
    xs = [46] + [213 + i * (818 - 213) / n for i in range(n + 1)]
    ys = [115, 144] + [174 + i * (23 + f * 2) for i in range(rows + 1)]
    spec = {
        "tables": [
            {"box": [xs[0], ys[0], xs[-1], ys[-1]], "rows": rows + 2, "cols": n + 1, "depth": 2}
        ],
        "cells": [],
    }
    cells = spec["cells"]

    def add(r, c, text, cs=1, rs=1, **rest):
        left, t, right, b = xs[c], ys[r], xs[c + cs], ys[r + rs]
        id_ = len(cells)
        cells.append(
            {
                "box": [left, t, right, b],
                "text": text,
                "t": 0,
                "r": r,
                "c": c,
                "rs": rs,
                "cs": cs,
                **rest,
            }
        )
        typeface = bold if r < 2 else font
        if pymupdf.get_text_length(text, fontname=typeface, fontsize=10) > right - left - 12:
            raise ValueError("Source label overrun")
        x, align = (
            ((left + right) / 2, "center")
            if r < 2
            else (left + 8, "left")
            if c == 0
            else (right - 9, "right")
        )
        place(page, text, x, (t + b) / 2 + 3.5, typeface, 10, align)
        return id_

    def boundary(y, start):
        for j in range(start, len(xs) - 1):
            left, r = xs[j] + 1.75, xs[j + 1] - 1.75
            if f == 0:
                segment(page, (left, y), (r, y))
            elif f == 1:
                mid = left + (r - left) * 0.61
                segment(page, (left, y), (mid - 1.5, y))
                segment(page, (mid + 1.5, y), (r, y))
            else:
                page.draw_rect((left, y - 0.48, r, y + 0.48), color=None, fill=(0.12, 0.21, 0.24))

    if flags["top"]:
        boundary(ys[0], 0)
    if flags["header"]:
        boundary(ys[1], 1)
        boundary(ys[2], 0)
    if flags["bottom"]:
        boundary(ys[-1], 0)
    if flags["interior"]:
        for i, y in enumerate(ys[3:-1]):
            boundary(y, 0 if i % 3 != 0 else 1)
    for j, x in enumerate(xs):
        start = int(j >= 2 and j % 2 == 0)
        if family == "rails":
            segment(page, (x, ys[start]), (x, ys[-1]))
        if family == "ticks":
            for t, b in zip(ys[start:-1], ys[start + 1 :], strict=True):
                segment(page, (x, t + 2), (x, b - 2))

    place(page, "Dimensional inspection register", 46, 43, bold, 16)
    place(
        page,
        "Signed deviation from nominal in micrometres. Parentheses indicate negative readings.",
        46,
        72,
        font,
    )
    add(0, 0, "Component", rs=2)
    parents = [add(0, 1 + 2 * k, PARENTS[k], cs=2) for k in range(groups)]
    leaves = [add(1, j + 1, str(2024 - j % 2)) for j in range(n)]
    order = sorted(LABELS, key=lambda label: random_int(key, label))
    for i, name in enumerate(order[:rows]):
        label = add(i + 2, 0, name)
        for j in range(n):
            text, value = qty(family, key, i, j)
            add(
                i + 2,
                j + 1,
                text,
                decimal=value,
                label=label,
                heads=[parents[j // 2], leaves[j]],
                subtotal=False,
            )
    place(page, "Retain this register with the original inspection pack.", 46, ys[-1] + 42, font)
    return spec


def control(page, name):
    place(page, "Calibration work instruction", 46, 47, "hebo", 16)
    place(page, "Retain this sheet at the inspection bench.", 46, 74)
    if name == "drawing":
        for r in (42, 85, 128):
            page.draw_circle((382, 337), r, color=(0, 0, 0), width=0.8)
        segment(page, (135, 337), (620, 337))
        segment(page, (382, 152), (382, 556))
        for angle in (0, 90, 180, 270):
            x, y = {0: (650, 340), 90: (390, 175), 180: (78, 340), 270: (398, 540)}[angle]
            place(page, str(angle) + " deg", x, y)
        place(page, "Verify drift remains between -15.23 and 26.90 before release.", 46, 608)
    elif name == "stamp":
        for x, y, label in ((62, 170, "Received"), (315, 298, "Inspected"), (562, 442, "Approved")):
            page.draw_rect((x, y, x + 161, y + 94))
            page.draw_rect((x + 6, y + 6, x + 155, y + 88))
            place(page, label, x + 79, y + 37, "tibo", 14, "center")
            segment(page, (x + 22, y + 72), (x + 138, y + 72))
    else:
        lines = (
            "Clean oil and grit from both ends of the fixture.",
            "Turn the dial until its lowest point reaches -25.62.",
            "Inspect the bearing for scratches and replace as required.",
            "Compare the final reading with the target of 128.05.",
            "Return both clamps to their original positions.",
        )
        for i, line in enumerate(lines):
            y = 136 + i * 76
            if name == "checks":
                page.draw_rect((54, y - 10, 64, y))
            if name == "boxes":
                page.draw_rect((54, y - 28, 611, y + 16))
            if name == "steps":
                place(page, str(i + 1) + ".", 49, y, "hebo")
                segment(page, (44, y + 14), (188, y + 14))
                segment(page, (192, y + 14), (371, y + 14))
            place(page, line, 86, y, "tiro", 12)
        if name == "memo":
            segment(page, (46, 93), (690, 93))
            segment(page, (46, 564), (690, 564))
    return {"tables": [], "cells": []}


def preflight(pdf, spec):
    words = [[] for _ in spec["cells"]]
    with pymupdf.open(pdf) as doc:
        for x, y, r, b, text, *_ in doc[0].get_text("words", sort=False):
            hits = [
                k for k, c in enumerate(spec["cells"]) if within(c["box"], (x + r) / 2, (y + b) / 2)
            ]
            if len(hits) > 1:
                raise ValueError("Multiple source cells")
            if hits:
                words[hits[0]].append(text)
    if [" ".join(ws) for ws in words] != [c["text"] for c in spec["cells"]]:
        raise ValueError("PDF content disagrees with reference")


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    designs = {}
    pages = {}

    def build(family, bits):
        key = "a" + sha(f"{SEED}-{family}-{bits}".encode())[:12]
        path = folder / (key + ".pdf")
        flags = dict(zip(FACTORS, bits, strict=True)) if bits else {}
        with pymupdf.open() as doc:
            page = doc.new_page(width=864, height=690)
            spec = inspection(page, family, flags, key) if bits else control(page, family)
            doc.save(path, no_new_id=True, deflate=False)
        preflight(path, spec)
        designs[key] = spec
        pages[key] = {
            "case": key,
            "family": family,
            "factors": flags,
            "pdf": sha(path.read_bytes()),
        }

    for family in FAMILIES:
        for bits in product((0, 1), repeat=4):
            build(family, bits)
    for family in CONTROLS:
        build(family, ())
    if len({p["pdf"] for p in pages.values()}) != 54:
        raise ValueError("Repeated source")
    raw = json.dumps(
        {"designs": designs, "pages": pages}, sort_keys=True, separators=(",", ":")
    ).encode()
    (root / "truth.json").write_bytes(raw)
    return sha(raw)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    print(generate(parser.parse_args().work))
