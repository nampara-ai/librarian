"""Check for exact source or page overlaps with prior native test inputs."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from record_reserve.frb_overlap import collect  # noqa: E402


def main():
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    root, dp, pb = map(Path, sys.argv[1:])
    sizes, full, words, pixels = collect((root / "pdfs").glob("*.pdf"))
    if sizes["files"] != 5:
        raise ValueError("Expected five pages")
    counts = {"sources": sizes}
    for name, folder, n in [("dp", dp, 200), ("parsebench", pb, 1010)]:
        totals, f, t, p = collect(folder.rglob("*.pdf"))
        if totals["files"] != n:
            raise ValueError("Unexpected corpus")
        counts[name] = dict(
            **totals,
            matching_files=len(full & f),
            matching_words=len(words & t),
            matching_pixels=len(pixels & p),
        )
    print(json.dumps(counts, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
