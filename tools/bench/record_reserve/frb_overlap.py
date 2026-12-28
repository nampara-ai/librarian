"""Compute only aggregate exact byte or normalized page matches across local PDF sets."""

import hashlib
import json
import re
import sys
import unicodedata
from pathlib import Path

import pymupdf as pdf


def page_id(page):
    text = unicodedata.normalize("NFKC", page.get_text()).casefold()
    tokens = sorted(re.findall(r"[a-z0-9]+", text))
    return hashlib.sha256(" ".join(tokens).encode()).digest() if tokens else None


def collect(paths):
    digests, texts, images = set(), set(), set()
    counts = {"files": 0, "pages": 0, "empty_pages": 0}
    for p in paths:
        counts["files"] += 1
        digests.add(hashlib.sha256(p.read_bytes()).digest())
        with pdf.open(p) as doc:
            for page in doc:
                counts["pages"] += 1
                size = 96 / max(page.rect.width, page.rect.height)
                pix = page.get_pixmap(matrix=pdf.Matrix(size, size), colorspace=pdf.csGRAY)
                images.add(hashlib.sha256(pix.samples).digest())
                value = page_id(page)
                if value is None:
                    counts["empty_pages"] += 1
                else:
                    texts.add(value)
    return counts, digests, texts, images


def run(folder, others):
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    results = []
    counts, raw, texts, images = collect(folder.glob("*.pdf"))
    if counts["files"] != 15:
        raise ValueError("Expect 15 full release PDFs")
    for name in others:
        counts2, b, t, pixels = collect(Path(name).rglob("*.pdf"))
        if not counts2["files"]:
            raise ValueError("Empty comparison set")
        results.append(
            {
                **counts2,
                "byte_overlaps": len(raw & b),
                "page_text_overlaps": len(texts & t),
                "page_pixel_overlaps": len(images & pixels),
            }
        )
    return {"full_archives": counts, "comparisons": results}


if __name__ == "__main__":
    print(json.dumps(run(Path(sys.argv[1]), sys.argv[2:]), indent=2))
