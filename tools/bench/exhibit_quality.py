#!/usr/bin/env python3
"""Check whole tables and numeric cells on fresh synthetic cost exhibits.

Create one image-only PDF per exhibit at 150 dpi. Independently score Fast,
Selective OCR and Selective plus structure on the same cell coordinates.
No example data, text, page scores or alignment corrections are reported.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import subprocess
import sys
import time

import fitz

from table_student import labels, matrix, norm


def raster(source, dest):
    with fitz.open(source) as original, fitz.open() as doc:
        page = original[0]
        image = page.get_pixmap(dpi=150, colorspace=fitz.csGRAY, alpha=False)
        replica = doc.new_page(width=page.rect.width, height=page.rect.height)
        replica.insert_image(replica.rect, stream=image.tobytes("png"))
        doc.save(dest, no_new_id=True)


def score(layout, ref, stats):
    doc = layout["document"]
    p = doc["stats"]
    if (p["unassigned_words"] or p["duplicated_words"] or
            p["chars_in"] != p["chars_out"] + p["hyphens_removed"]):
        raise ValueError("accounting failure")
    tables = [e for e in doc["elements"] if e.get("cells")]
    grid = matrix(tables) or []
    stats["pages"] += 1
    stats["one_table"] += len(tables) == 1
    stats["exact_grids"] += grid == ref
    numeric_errors = 0
    for r, row in enumerate(ref):
        for c, expected in enumerate(row):
            if not any(ch.isnumeric() for ch in expected):
                continue
            stats["numeric_cells"] += 1
            value = grid[r][c] if r < len(grid) and c < len(grid[r]) else ""
            if norm(value) == expected:
                stats["exact_numeric_cells"] += 1
            else:
                numeric_errors += 1
                stats["wrong_nonempty" if value else "missing_or_ambiguous"] += 1
    stats["any_numeric_error"] += bool(numeric_errors)
    tier = doc["pages"][0]["tier"]
    stats[tier] += 1
    if tier == "deterministic":
        stats["deterministic_with_numeric_error"] += bool(numeric_errors)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for k in ("binary", "library", "pdfium", "exhibits", "out"):
        p.add_argument("--" + k, type=Path, required=True)
    p.add_argument("--count", type=int, choices=(48, 72), default=48)
    args = p.parse_args()
    args.out.mkdir(mode=0o700)
    originals, scans = args.out / "original", args.out / "scan"
    originals.mkdir()
    scans.mkdir()
    cases = sorted(args.exhibits.glob("*.pdf"))
    if len(cases) != args.count:
        raise ValueError("unexpected exhibit count")
    for src in cases:
        (originals / src.name).write_bytes(src.read_bytes())
        raster(src, scans / src.name)
    profiles = {"native": (originals, []),
                "scans": (scans, ["--ocr=selective"]),
                "native_structure": (originals, ["--structure=all"]),
                "scan_structure": (scans, ["--ocr=selective", "--structure=all"])}
    data = {}
    for name, (inputs, flags) in profiles.items():
        stats = Counter()
        dest = args.out / name
        start = time.monotonic()
        cmd = [args.binary, "--library", args.library, "parse", inputs, "-o", dest,
               "--create-output", "--pdfium", args.pdfium, "--words", "--json", "--jobs", "1", *flags]
        run = subprocess.run(cmd, capture_output=True, check=True)
        seconds = time.monotonic() - start
        rows = [json.loads(line) for line in run.stdout.splitlines() if line]
        if len(rows) != len(cases):
            raise ValueError("incomplete export")
        stats["ocr_pages"] = sum(row["ocr_pages"] for row in rows)
        for src in cases:
            layout = json.loads((dest / (src.stem + ".layout.json")).read_text())
            score(layout, labels(src.with_suffix(".json")), stats)
        print(name, stats["exact_grids"], "exact tables", file=sys.stderr, flush=True)
        data[name] = dict(flags=flags, wall_seconds=seconds, counts=dict(stats))
    print(json.dumps(data, indent=2))


if __name__ == "__main__":
    main()
