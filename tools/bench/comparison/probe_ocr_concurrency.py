#!/usr/bin/env python3
r"""Controlled Linux OCR staging experiment. Python 3.11+, Pillow 10.1+ with FreeType.

    taskset -c 0-3 python3 probe_ocr_concurrency.py --binary /path/to/librarian \
        --library /path/to/library > result.json

Use a temporary filesystem with hard links and fine-grained ctime. A sibling
batch repeatedly stages and removes links to amplify a narrow timing window.
Both intervention arms have identical sibling activity. The last arm runs two
real parsers with independent copies. This tests causality under forced overlap,
not the incidence of collisions or the quality of the recognized text.
"""
import argparse
import hashlib
import json
import os
import subprocess
import tempfile
import threading
import time
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont
from PIL import __version__ as pillow_version
from trial_parsebench import digest as sha
from trial_parsebench import stage as stage_copy


def fingerprint(files):
    return hashlib.sha256("".join(sha(p) for p in files).encode()).hexdigest()


def scans(root, count):
    font = ImageFont.load_default(size=29)
    for i in range(count):
        image = Image.new("L", (1050, 1350), 255)
        draw = ImageDraw.Draw(image)
        draw.text((55, 55), f"Warehouse inspection log   {i + 1:04d}", 0, font)
        for j in range(18):
            draw.text((55, 145 + 63 * j),
                      f"Bay {j + 1:02d}    Inspected {30 + i + j} crates    Shelf {i+1}-{j+1:02d}",
                      0, font)
        path = root / f"log-{i:03d}.pdf"
        image.save(path, resolution=125, quality=90, creationDate=None, modDate=None)
        yield path


def churn(sources, sibling, stop):
    cycles = 0
    while not stop.wait(0.04):
        for src in sources:
            os.link(src, sibling / src.name)
        for src in sources:
            (sibling / src.name).unlink()
        cycles += 1
    return cycles


def run(args, root, sources, stage, compete=False):
    incoming, output, sibling = root / "pdfs", root / "out", root / "sibling"
    incoming.mkdir(parents=True)
    sibling.mkdir()
    staged = [incoming / src.name for src in sources]
    for src, dst in zip(sources, staged, strict=True):
        ticket = stage(src, dst)
        if dst.samefile(src) != (stage is os.link) or sha(src) != sha(dst):
            raise RuntimeError("Invalid input stage")
        if stage is stage_copy and ticket != bytes.fromhex(sha(src)):
            raise RuntimeError("Staging digest differs from original")
    stamps = [p.stat() for p in staged]
    cmd = [args.binary, "--library", args.library, "parse", incoming, "-o", output,
           "--pdfium", args.pdfium, "--create-output", "--words", "--furniture", "--json",
           "--jobs", str(args.jobs), "--link-labels", "--ocr=selective"]
    stop = threading.Event()
    with ThreadPoolExecutor(max_workers=1) as pool:
        activity = pool.submit(churn, sources, sibling, stop) if compete else None
        start = time.monotonic()
        try:
            proc = subprocess.run(cmd, env={**os.environ, "PATH": str(root / "no-tools")},
                                  capture_output=True, timeout=300)
        finally:
            end = time.monotonic()
            stop.set()
        cycles = activity.result() if activity else 0
    rows = [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]
    errors = Counter("source_changed" if "changed during parsing" in r["error"] else "other"
                     for r in rows if "error" in r)
    ok = [r for r in rows if "error" not in r]
    md = sorted(output.glob("*.md"))
    complete = (Counter(r["source"] for r in rows) == Counter(map(str, staged))
                and {p.stem for p in md} == {Path(r["source"]).stem for r in ok})
    final = [p.stat() for p in staged]
    result = dict(status=proc.returncode, stderr_bytes=len(proc.stderr), errors=dict(errors),
                  seconds=round(end - start, 3), sibling_cycles=cycles, rows=len(rows),
                  ctime_changes=sum(a.st_ctime_ns != b.st_ctime_ns for a, b in zip(stamps, final, strict=True)),
                  stable_file_and_mtime=all(os.path.samestat(a, b) and a.st_mtime_ns == b.st_mtime_ns
                                            for a, b in zip(stamps, final, strict=True)),
                  same_bytes=fingerprint(staged) == fingerprint(sources),
                  complete_accounting=complete,
                  ocr_successes=sum(r["ocr_pages"] == r["pages"] == 1 and r["words"] > 0
                                    and r["attempts"] == 1 and not r["note"]
                                    and not r["already_parsed"] for r in ok),
                  markdown_sha256=fingerprint(md) if md else None)
    return result, start, end


def experiment(args, root):
    sources = list(scans(root, args.files))
    initial = fingerprint(sources)
    control = run(args, root / "quiet", sources, os.link)[0]
    linked = run(args, root / "links", sources, os.link, True)[0]
    copied = run(args, root / "copies", sources, stage_copy, True)[0]
    with ThreadPoolExecutor(max_workers=2) as pool:
        futures = [pool.submit(run, args, root / name, sources, stage_copy)
                   for name in ("left", "right")]
        (left, a, b), (right, c, d) = [f.result() for f in futures]
    overlap = max(0, min(b, d) - max(a, c))
    clean = all(r["status"] == 0 and r["ocr_successes"] == args.files
                and r["ctime_changes"] == 0 and r["markdown_sha256"] == control["markdown_sha256"]
                for r in (control, copied, left, right))
    collision = (linked["status"] == 1 and linked["stderr_bytes"] == 0
                 and set(linked["errors"]) == {"source_changed"}
                 and linked["ctime_changes"] == args.files)
    valid = (initial == fingerprint(sources) and overlap > 0 and copied["sibling_cycles"] > 0
             and linked["sibling_cycles"] > 0
             and all(r["same_bytes"] and r["stable_file_and_mtime"] and r["complete_accounting"]
                     for r in (control, linked, copied, left, right)))
    engines = args.library / "engines"
    assets = sorted(p for pattern in ("det/inference.*", "rec*/inference.*", "onnxruntime/lib/*.so*")
                    for p in engines.glob(pattern) if p.is_file())
    return dict(passed=valid and collision and clean, binary_sha256=sha(args.binary),
                pdfium_sha256=sha(args.pdfium), pillow=pillow_version, input_sha256=initial,
                local_ocr_assets_sha256=fingerprint(assets),
                files=args.files, jobs_per_parser=args.jobs, cpus=sorted(os.sched_getaffinity(0)),
                quiet_links=control, stressed_links=linked, stressed_copies=copied,
                concurrent_copies=[left, right], overlap_seconds=round(overlap, 3))


def main():
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--library", type=Path, required=True)
    cli.add_argument("--pdfium", type=Path)
    cli.add_argument("--jobs", type=int, choices=range(1, 5), default=2)
    cli.add_argument("--files", type=int, default=6)
    args = cli.parse_args()
    if args.files < args.jobs:
        cli.error("Use at least one scan per job")
    args.binary = args.binary.resolve(strict=True)
    args.library = args.library.resolve(strict=True)
    args.pdfium = (args.pdfium or args.library / "engines/pdfium/lib/libpdfium.so").resolve(strict=True)
    with tempfile.TemporaryDirectory() as temp:
        report = experiment(args, Path(temp).resolve())
    print(json.dumps(report, indent=2))
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
