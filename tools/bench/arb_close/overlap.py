"""Screen the confirmation panel against the prior benchmarks and financial studies."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from record_reserve.frb_overlap import collect  # noqa: E402


def summary(sources, compared):
    def token(z):
        return z.hex() if isinstance(z, bytes) else z

    require_sizes = {"dp": 200, "parsebench": 1010, "history": 177}
    totals, *signatures = sources
    if totals["files"] != 12 or set(compared) != set(require_sizes):
        raise ValueError("Inventory changed")
    counts = {"sources": totals}
    for name, (stats, *others) in compared.items():
        if stats["files"] != require_sizes[name]:
            raise ValueError("Wrong panel size")
        counts[name] = dict(stats)
        for key, ours, theirs in zip(
            ("matching_files", "matching_words", "matching_pixels"), signatures, others, strict=True
        ):
            counts[name][key] = len(set(map(token, ours)) & set(map(token, theirs)))
    print(json.dumps(counts, sort_keys=True, indent=2))


def main():
    pdf.TOOLS.mupdf_display_errors(False)
    pdf.TOOLS.mupdf_display_warnings(False)
    root, dp, pb, *history = map(Path, sys.argv[1:])
    summary(
        collect((root / "pdfs").glob("*.pdf")),
        dict(
            dp=collect(dp.rglob("*.pdf")),
            parsebench=collect(pb.rglob("*.pdf")),
            history=collect(p for folder in history for p in folder.glob("*.pdf")),
        ),
    )


if __name__ == "__main__":
    main()
