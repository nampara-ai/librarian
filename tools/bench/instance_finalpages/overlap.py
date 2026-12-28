"""Aggregate earlier page signatures by statement opening and continuation."""

import hashlib
import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from record_reserve.frb_overlap import collect, page_id  # noqa: E402


def summary(root, comparison):
    ids = {"opening": [], "continuation": []}
    for src in sorted((root / "pdfs").glob("*.pdf")):
        with pdf.open(src) as doc:
            for i, p in enumerate(doc):
                size = 96 / max(p.rect.width, p.rect.height)
                gray = p.get_pixmap(matrix=pdf.Matrix(size, size), colorspace=pdf.csGRAY)
                ids["opening" if i == 0 else "continuation"].append(
                    (page_id(p).hex(), hashlib.sha256(gray.samples).hexdigest())
                )
    if len(ids["opening"]) != 4 or len(ids["continuation"]) != 4:
        raise ValueError("Page count")
    out = {}
    for panel, (stats, _, texts, pixels) in comparison.items():
        if stats["files"] != {"dp": 200, "parsebench": 1010, "history": 204}[panel]:
            raise ValueError(panel)
        signatures = [{d.hex() if isinstance(d, bytes) else d for d in g} for g in (texts, pixels)]
        out[panel] = dict(stats)
        for category, items in ids.items():
            out[panel][category] = {"pages": len(items)}
            for i, kind in enumerate(("token_matches", "pixel_matches")):
                out[panel][category][kind] = sum(item[i] in signatures[i] for item in items)
    return out


if __name__ == "__main__":
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    root, dp, pb, *prior = map(Path, sys.argv[1:])
    groups = dict(
        dp=collect(dp.rglob("*.pdf")),
        parsebench=collect(pb.rglob("*.pdf")),
        history=collect(p for folder in prior for p in folder.glob("*.pdf")),
    )
    print(json.dumps(summary(root, groups), sort_keys=True, indent=2))
