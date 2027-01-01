"""Public PDF rendering comparison. Run from a fresh directory in Linux.

python dpi_compare.py LIBRARIAN_ROOT MANIFEST PDF_DIR > dpi-results.json

Use tools/meridian from Librarian fdae534f and docs/visible-print/manifest.json
from afbf4579b25bbac0d339c476991c7d731e690563. Fetch original public PDFs from
the manifest into PDF_DIR/<id>.pdf. Requires the local Meridian base dependencies,
Tesseract 5 with English and pypdfium2. This script reads only composited pixels
from the PDFs and outputs aggregate measurements. No training or label-guided
cropping is performed. Each method runs in a fresh Linux child process.
"""

import hashlib
import json
import math
import os
import resource
import subprocess
import sys
import time
from pathlib import Path

CASES = [
    ("usgs-water-cycle", 1),
    ("census-resident-growth", 1),
    ("nasa-solar-system", 2),
    ("fed-minutes-1936", 2),
    ("usda-wood-17", 14),
]
LANES = ["fixed180", "post5", "strict5", "meridian", "tiles180"]
CAP = 5_000_000
MANIFEST_HASH = "67e7b7c67e8a94bb340c197560e99d992028ab1d5e0a83f19cb1cd2501f73d88"


def fit_scale(w, h, dpi=180, budget=CAP, longest=12_000):
    """Guarantee a hard area and side limit on the ceil-rounded dimensions."""
    if not all(math.isfinite(x) and x > 0 for x in (w, h, dpi)) or not 0 < w * h < math.inf:
        raise ValueError("invalid page size")
    if not all(type(x) is int and x >= 1 for x in (budget, longest)):
        raise ValueError("invalid limit")
    ideal = min(dpi / 72, math.sqrt(budget / (w * h)), longest / max(w, h))

    def fits(scale):
        x, y = math.ceil(w * scale), math.ceil(h * scale)
        return x >= 1 and y >= 1 and max(x, y) <= longest and x * y <= budget

    if fits(ideal):
        return ideal
    lo, hi = 0.0, ideal
    for _ in range(64):
        mid = (lo + hi) / 2
        if fits(mid):
            lo = mid
        else:
            hi = mid
    if not fits(lo):
        raise ValueError("unrepresentable page")
    return lo


def render(page, scale, margins=(0, 0, 0, 0)):
    # PDFium rounds each margin up. Choose a value inside the matching interval.
    crop = tuple(max(v - 0.25, 0) / scale for v in margins)
    bm = page.render(scale=scale, draw_annots=True, crop=crop)
    try:
        return bm.to_pil().convert("RGB")
    finally:
        bm.close()


def tile_windows(width, height):
    if width * height <= CAP:
        yield (0, 0, width, height), (0, 0, width, height)
        return
    margin = 72
    stride = math.isqrt(CAP) - 2 * margin
    nx, ny = math.ceil(width / stride), math.ceil(height / stride)
    for j in range(ny):
        for i in range(nx):
            x, y = width * i // nx, height * j // ny
            r, b = width * (i + 1) // nx, height * (j + 1) // ny
            yield (
                (x, y, r, b),
                (
                    max(x - margin, 0),
                    max(y - margin, 0),
                    min(r + margin, width),
                    min(b + margin, height),
                ),
            )


def probe(root, pdf_path, page_no, lane):
    sys.path.insert(0, str(root / "tools" / "meridian"))
    import pypdfium2 as pdf
    from capture import Source, acquire

    start = time.perf_counter()
    source = Source(pdf_path)
    page = source.doc[page_no - 1]
    w, h = page.get_size()
    if max(w, h) > 4000 or w * h * 6.25 > 34_000_000:
        raise ValueError("Outside the intended range for the fixed-resolution control")
    scale = 180 / 72
    if lane == "meridian" and hasattr(source, "page_scale"):
        scale = source.page_scale(page_no, 216)
    elif lane == "meridian":
        scale = min(216 / 72, math.sqrt(12_000_000 / (w * h)), 12000 / max(w, h))
    elif lane == "post5":
        scale = min(scale, scale * math.sqrt(CAP / (w * h * scale**2)))
    elif lane == "strict5":
        scale = fit_scale(w, h)
    W, H = math.ceil(w * scale), math.ceil(h * scale)
    windows = list(tile_windows(W, H)) if lane == "tiles180" else [((0, 0, W, H), (0, 0, W, H))]
    words, statuses, areas = [], [], []
    timeouts = 0
    render_s = 0.0
    for (x, y, r, b), (left, top, right, bottom) in windows:
        begin = time.perf_counter()
        if lane == "meridian":
            image = source.page(page_no, 216, False)[0]
        else:
            image = render(page, scale, (left, H - bottom, W - right, top))
        render_s += time.perf_counter() - begin
        if image.size != (right - left, bottom - top):
            raise ValueError("unexpected output geometry")
        areas.append(image.width * image.height)
        if lane in ("strict5", "tiles180") and areas[-1] > CAP:
            raise ValueError("pixel limit exceeded")
        status, local_words, log = acquire(image, [], "composite_only", "eng")
        timeouts += sum(z.get("error") == "TimeoutExpired" for z in log["attempts"])
        statuses.append(status)
        for word in local_words:
            x0, t, u, v = word["box"]
            if x <= left + (x0 + u) / 2 < r and y <= top + (t + v) / 2 < b:
                words.append(dict(word, box=[x0 + left, t + top, u + left, v + top]))
        image.close()
        del image
    page.close()
    source.close()
    elapsed = time.perf_counter() - start
    status = (
        "blank"
        if set(statuses) == {"blank"}
        else (
            "failed" if "failed" in statuses else "uncertain" if "uncertain" in statuses else "read"
        )
    )
    stats = {
        "method": lane,
        "source_pt": [w, h],
        "dpi": round(scale * 72, 5),
        "logical_size": [W, H],
        "peak_render_pixels": max(areas),
        "total_render_pixels": sum(areas),
        "parts": len(areas),
        "status": status,
        "word_count": len(words),
        "ocr_timeouts": timeouts,
        "render_s": round(render_s, 3),
        "elapsed_s": round(elapsed, 3),
        "worker_peak_kib": resource.getrusage(resource.RUSAGE_SELF).ru_maxrss,
        "child_peak_kib": resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss,
        "pypdfium2": str(pdf.PYPDFIUM_INFO),
        "pdfium": str(pdf.PDFIUM_INFO),
    }
    return stats, {"status": status, "words": words, "width": W, "height": H}


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def run(argv):
    if len(argv) not in (3, 5):
        raise SystemExit(
            "Usage: dpi_compare.py LIBRARIAN_ROOT MANIFEST PDF_DIR [case_index method_index]"
        )
    root, manifest, directory = [Path(p).resolve() for p in argv[:3]]
    if sha(manifest) != MANIFEST_HASH:
        raise ValueError("Check the public controls manifest")
    docs = {d["id"]: d for d in json.loads(manifest.read_bytes())["documents"]}
    if len(argv) == 5:
        i, j = map(int, argv[3:])
        id_, page_no = CASES[i]
        path = directory / (id_ + ".pdf")
        if sha(path) != docs[id_]["sha256"]:
            raise ValueError("Unexpected PDF")
        stats, page = probe(root, path, page_no, LANES[j])
        from visible_score import check_page

        ref = next(p for p in docs[id_]["pages"] if p["physical_page"] == page_no)
        counts, _ = check_page(ref, page, "missing")
        stats.update(
            id=id_,
            page=page_no,
            phrases=counts["phrases"],
            hits=counts["phrases_matched"],
            blank_verified=counts["blank_verified"],
            background_word_centers=counts["background_word_centers"],
        )
        print(json.dumps(stats))
        return
    results = []
    for i, (id_, page_no) in enumerate(CASES):
        for j, lane in enumerate(LANES):
            cmd = [sys.executable, "-B", __file__, *argv[:3], str(i), str(j)]
            env = dict(
                os.environ,
                OPENBLAS_NUM_THREADS="1",
                OMP_NUM_THREADS="1",
                OMP_THREAD_LIMIT="1",
            )
            row = json.loads(subprocess.check_output(cmd, env=env))
            results.append(row)
            print(
                id_,
                page_no,
                lane,
                row["hits"],
                row["phrases"],
                row["peak_render_pixels"],
                row["elapsed_s"],
                row["ocr_timeouts"],
                file=sys.stderr,
                flush=True,
            )
    print(
        json.dumps(
            {
                "manifest_sha256": MANIFEST_HASH,
                "tesseract": subprocess.check_output(
                    ["tesseract", "--version"], text=True
                ).splitlines()[0],
                "results": results,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    run(sys.argv[1:])
