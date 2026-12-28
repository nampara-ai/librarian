"""Additional overlap screen against existing financial trials."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from record_reserve.frb_overlap import collect  # noqa: E402


def main():
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    root, *directories = map(Path, sys.argv[1:])
    sources, raw, tokens, pixels = collect((root / "pdfs").glob("*.pdf"))
    pages, f, w, p = collect(
        path for folder in directories for path in sorted(folder.glob("*.pdf"))
    )
    if sources["files"] != 5 or pages["files"] != 102:
        raise ValueError("Check source count")
    print(
        json.dumps(
            dict(
                sources=sources,
                prior=pages,
                matching_files=len(f & raw),
                matching_words=len(w & tokens),
                matching_pixels=len(p & pixels),
            ),
            sort_keys=True,
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
