"""Validate both measurements and emit Markdown tables from the result files."""

import json
import sys
from pathlib import Path

from dpi_compare import CAP, CASES, LANES, MANIFEST_HASH

LABEL = {
    "fixed180": "Fixed 180 DPI",
    "post5": "X formula",
    "strict5": "Strict 5 MP",
    "meridian": "Meridian default",
    "tiles180": "180 DPI tiles",
}


def load_results(path, cases, methods):
    data = json.loads(Path(path).read_bytes())
    if data.get("manifest_sha256", MANIFEST_HASH) != MANIFEST_HASH:
        raise ValueError("Wrong control manifest")
    rows = data["results"]
    keys = [(row["id"], row["page"], row["method"]) for row in rows]
    expected = [(key, n, method) for key, n in cases for method in methods]
    if sorted(keys) != sorted(expected):
        raise ValueError("Incomplete run or duplicate cases")
    return {(row["id"], row["method"]): row for row in rows}


def main(base, detect):
    results = load_results(base, CASES, LANES)
    neural = load_results(detect, CASES[:2], LANES[:-1])
    print("## CPU measurements\n")
    print(
        "Each fraction counts visible phrases matched in their annotated locations. "
        "The scorer normalizes case and punctuation and requires consecutive whole-word tokens. "
        "Each method uses the same public phrases. The expected text and boxes go to the scorer "
        "after OCR. The controls are a small convenience sample.\n"
    )
    print("### Meridian Tesseract acquisition\n")
    print("| Method | USGS | Census | NASA | Fed | Total | Blank verified |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for method in LANES:
        rows = [results[k, method] for k, _ in CASES]
        if method in {"strict5", "tiles180"}:
            assert max(row["peak_render_pixels"] for row in rows) <= CAP
        hits = sum(row["hits"] for row in rows)
        total = sum(row["phrases"] for row in rows)
        counts = " | ".join(f"{r['hits']}/{r['phrases']}" for r in rows[:-1])
        print(f"| {LABEL[method]} | {counts} | {hits}/{total} | {rows[-1]['blank_verified']}/1 |")
    timeouts = sum(row["ocr_timeouts"] for row in results.values())
    print(
        f"\nThe 25 cases logged {timeouts} Tesseract timeouts. "
        "The baseline uses Meridian's Source.page at 216 DPI and the default caps. "
        "The other methods use direct composited PDFium renders. "
        "All pass pixels through Meridian's acquire with English Tesseract and disabled native text. "
        "All methods skip downstream layout, corrections and export.\n"
    )
    print("### USGS poster, one physical page\n")
    print(
        "| Method | Effective DPI | Largest bitmap, pixels | Total rendered pixels | Worker peak MiB |"
    )
    print("|---|---:|---:|---:|---:|")
    for method in LANES:
        row = results[CASES[0][0], method]
        print(
            f"| {LABEL[method]} | {row['dpi']:.2f} | {row['peak_render_pixels']:,} | "
            f"{row['total_render_pixels']:,} | {row['worker_peak_kib'] / 1024:.1f} |"
        )
    print(
        "\nThe tile control splits oversized pages into an even grid with a 72-pixel halo, "
        "renders each clipped PDF region sequentially and keeps words whose centers fall in "
        "each tile's core. It uses 12 renders for USGS and four for Census. Tile boundaries, "
        "word order and local segmentation can affect the score.\n"
    )
    print("### Optional PP-OCRv6 small Spotter\n")
    print("| Method | USGS hits | USGS tensor | Census hits | Census tensor |")
    print("|---|---:|---|---:|---|")
    for method in LANES[:-1]:
        columns = []
        for key, _ in CASES[:2]:
            row = neural[key, method]
            assert row["image_size"] == results[key, method]["logical_size"]
            assert len(row["tensors"]) == 1
            columns.extend(
                [
                    f"{row['hits']}/{row['phrases']}",
                    " × ".join(map(str, row["tensors"][0])),
                ]
            )
        print(f"| {LABEL[method]} | " + " | ".join(columns) + " |")
    print(
        "\nThe separate Spotter run logs the actual ONNX detector input shape "
        "in batch, channel, height, width order. It uses Spotter.page, rounded boxes and "
        "Meridian's visible token filter. Tesseract fallback is disabled. "
        "The source raster changes the pixels available for recognition and the resampled detector "
        "input. The tensor shapes stayed fixed within each page.\n"
    )


if __name__ == "__main__":
    main(*sys.argv[1:])
