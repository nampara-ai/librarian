"""Aggregate exact source, page token and small raster overlaps."""

import argparse
import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_reserve.frb_overlap import collect  # noqa: E402


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("archive", type=Path)
    cli.add_argument("dp", type=Path)
    cli.add_argument("parsebench", type=Path)
    cli.add_argument("reserve", type=Path)
    a = cli.parse_args()
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    sizes, raw, text, raster = collect(a.archive.glob("*.pdf"))
    if sizes["files"] != 10:
        raise ValueError("Expected ten complete statements")
    pages, sliced, words, pixels = collect((a.archive.parent / "pdfs").glob("*.pdf"))
    if pages["files"] != 30:
        raise ValueError("Missing selected pages")
    result = {"source": sizes, "slices": pages}
    for tag, expected in (("dp", 200), ("parsebench", 1010), ("reserve", 15)):
        data, b, t, p = collect(getattr(a, tag).rglob("*.pdf"))
        if data["files"] != expected:
            raise ValueError(f"Check {tag} comparator")
        result[tag] = dict(
            **data,
            matching_files=len(raw & b),
            matching_page_tokens=len(text & t),
            matching_page_pixels=len(raster & p),
            matching_slices=len(sliced & b),
            matching_slice_words=len(words & t),
            matching_slice_pixels=len(pixels & p),
        )
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
