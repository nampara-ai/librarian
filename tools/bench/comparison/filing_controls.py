#!/usr/bin/env python3
"""Independent small-print, empty exhibit and table controls. Uses PyMuPDF.

One folder per run. Keep each template family together. Report exact coordinates,
not best alignment. Generated documents and recognized content stay in scratch.
"""
import argparse
import hashlib
import json
import os
import random
import re
import subprocess
import time
from collections import Counter, defaultdict
from pathlib import Path

import fitz
from trial_parsebench import PROFILES, checked_rows, digest


def write(page, x, y, s, size, font, gray=0, right=False):
    if right:
        x -= fitz.get_text_length(s, fontname=font, fontsize=size)
    page.insert_text((x, y), s, fontname=font, fontsize=size, color=(gray,))


def exhibits(page, series, i):
    """Small labels on mostly empty sheets, and unrelated graphical negatives."""
    if i < 6:
        if i:
            for n in range(i * 3):
                page.draw_rect((40+n*9, 70+n*8, 538-n*9, 680-n*8), color=(.5,), width=.6)
            page.draw_circle((310, 375), 45+i*4, color=(0,), width=2)
        return "blank_graphics", []
    rng = random.Random(3501 + series*73 + i)  # noqa: S311 - Reproducible benchmark sampling.
    ref = str(rng.randint(100000, 999999))
    date = f"20{rng.randint(12, 25)}"
    words = [f"Filed {date} request {ref}", "Clerk retains original"] if not series else [
        f"Received {ref} in {date}", "Return copy by mail"]
    size = [4.5, 5, 6, 7, 9, 11][i % 6]
    gray = [0, .4, .66][i // 6 - 1]
    x, y = (55, 98) if not series else (325, 684)
    for j, word in enumerate(words):
        write(page, x, y + j*size*1.6, word, size, "tiro" if series else "helv", gray)
    return "short_notice", words


def register(page, series, i):
    rng = random.Random(82919 + series*71 + i)  # noqa: S311 - Reproducible benchmark sampling.
    title = "Service register" if not series else "Schedule of disbursements"
    normal, bold = ("helv", "hebo") if not series else ("tiro", "tibo")
    write(page, 48, 66, title, 17, bold)
    write(page, 48, 96, "Verified entries for the review period", 11, normal)
    grid = [["Entry", "Description", "Units", "Rate", "Total"]]
    descriptions = ["Hand delivery", "Records search", "Certified copy", "Motion review"]
    if series:
        grid = [["District", "Posting", "Outlay", "Credit", "Balance"]]
    for j in range(8 + i % 4 * 3):
        units = rng.randint(2, 49)
        cents = rng.randint(100, 39101)
        if series:
            row = [rng.choice(["Lake", "West", "North", "South"]), f"2025-04-{j+1:02}",
                   f"{cents/100:.2f}", f"{units}.00", f"{cents/100 - units:,.2f}"]
        else:
            row = [str(1817+j), rng.choice(descriptions), str(units),
                   f"${cents/100:.2f}", f"${units*cents/100:,.2f}"]
        grid.append(row)
    edges = [48, 124, 290, 354, 446, 558] if not series else [48, 140, 247, 336, 452, 558]
    size = [8, 10, 12][i // 4]
    dy = size * (1.6 if i%2 else 2.2)
    start = 143
    for r, row in enumerate(grid):
        for c, txt in enumerate(row):
            x = edges[c]+5 if c < 2 else edges[c+1]-5
            write(page, x, start+r*dy, txt, size, normal if r else bold, right=c >= 2)
    if i % 4 in (1, 2):
        for r in range(len(grid)+1):
            y = start + r*dy - dy*.72
            page.draw_line((edges[0], y), (edges[-1], y), width=.65)
        if i % 4 == 2:
            for x in edges:
                page.draw_line((x, start-dy*.72), (x, start+(len(grid)-.72)*dy), width=.65)
    if i % 4 == 3:
        page.draw_line((edges[0], start+4), (edges[-1], start+4), width=.9)
    return "register", grid


def build(dest, series, group):
    refs = {}
    for i in range(24 if group == 'notices' else 12):
        with fitz.open() as doc:
            page = doc.new_page(width=612, height=792)
            kind, truth = (exhibits if group == 'notices' else register)(page, series, i)
            if group == "native":
                pdf = doc.tobytes(no_new_id=True)
            else:
                dpi = 160 if not series else 192
                image = page.get_pixmap(dpi=dpi, colorspace=fitz.csGRAY)
                with fitz.open() as scan:
                    dst = scan.new_page(width=612, height=792)
                    dst.insert_image(dst.rect, stream=image.tobytes("png"))
                    pdf = scan.tobytes(no_new_id=True)
            name = f"control-{i:02d}"
            refs[name] = kind, truth
            (dest / (name+".pdf")).write_bytes(pdf)
    return refs


def tally(report, layout, truth, md):
    kind, expected = truth
    doc = layout["document"]
    s = doc["stats"]
    if (s["unassigned_words"] or s["duplicated_words"] or
            s["chars_in"] != s["chars_out"] + s["hyphens_removed"]):
        raise ValueError("Word accounting failure")
    c = report[kind]
    c["pages"] += 1
    if kind == "register":
        tables = [e for e in doc["elements"] if e.get("cells")]
        grid = {}
        if len(tables) == 1:
            grid = {(v["row"], v["col"]): v["text"].strip() for v in tables[0]["cells"]}
        ref = {(r, j): v for r, row in enumerate(expected) for j, v in enumerate(row)}
        c["exact_grids"] += ref == grid
        for k, v in ref.items():
            if any(ch.isnumeric() for ch in v):
                c["numeric_cells"] += 1
                c["exact_numeric_cells"] += grid.get(k) == v
                c["incorrect_nonempty"] += bool(grid.get(k)) and grid[k] != v
    else:
        text = re.sub(r"<!--.*?-->|</?[^>]+>", " ", md, flags=re.S).strip()
        tokens = re.findall(r"\w+", text)
        wanted = " ".join(expected).split()
        c["exact_tokens"] += tokens == wanted
        c["unexpected_visible_mark"] += not wanted and bool(text)
        c["empty"] += not text
        c["matched_words"] += sum((Counter(tokens) & Counter(wanted)).values())
        c["expected_words"] += len(wanted)
        c["extra_words"] += sum((Counter(tokens) - Counter(wanted)).values())
        c["exact_digit_sequences"] += [v for v in tokens if any(map(str.isdigit, v))] == [
            v for v in wanted if v.isdigit()]


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    for field in ("binary", "library", "out"):
        cli.add_argument("--"+field, type=Path, required=True)
    cli.add_argument("--group", choices=("notices", "native", "scans"), required=True)
    cli.add_argument("--mode", choices=PROFILES, required=True)
    cli.add_argument("--series", type=int, choices=(0, 1), required=True)
    cli.add_argument("--jobs", type=int, default=2)
    args = cli.parse_args()
    root = args.out.resolve()
    src = root / "input"
    dst = root / "output"
    root.mkdir(mode=0o700)
    src.mkdir()
    refs = build(src, args.series, args.group)
    files = sorted(src.glob("*.pdf"))
    flags = ["--json", "--words", "--furniture", "--link-labels", "--create-output",
             "--jobs", str(args.jobs), *PROFILES[args.mode]]
    cmd = [args.binary.resolve(), "--library", args.library.resolve(), "parse", src, "-o", dst,
           "--pdfium", args.library.resolve()/"engines/pdfium/lib/libpdfium.so", *flags]
    start = time.monotonic()
    result = subprocess.run(cmd, capture_output=True, env={**os.environ, "PATH": str(src)})
    wall = time.monotonic() - start
    rows = checked_rows(result, src, files)
    report = defaultdict(Counter)
    for name, truth in refs.items():
        layout = json.loads((dst / (name+".layout.json")).read_text())
        tally(report, layout, truth, (dst / (name+".md")).read_text())
    print(json.dumps(dict(group=args.group, series=args.series, flags=flags,
                          pymupdf=fitz.VersionBind, binary_sha256=digest(args.binary),
                          input_sha256=hashlib.sha256("".join(map(digest, files)).encode()).hexdigest(),
                          pages=sum(r["pages"] for r in rows), elapsed_s=wall,
                          ocr_pages=sum(r["ocr_pages"] for r in rows), results=report), indent=2))


if __name__ == "__main__":
    main()
