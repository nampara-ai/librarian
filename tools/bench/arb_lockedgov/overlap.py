"""Screen the selected BEA pages against previous benchmark groups."""

import argparse
import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_reserve.frb_overlap import collect  # noqa: E402


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("slices", type=Path)
    groups = dict(
        dp=200,
        parsebench=1010,
        reserve=15,
        treasury=10,
        canada=19,
        prior_bea=1,
        bls=12,
        monthly_bea=12,
        regional_bea=8,
        issuers=5,
        future=5,
        final=13,
        review=3,
        transactions=24,
        quarterly=24,
        beyond=10,
        temporal=5,
    )
    for name in groups:
        cli.add_argument(name, type=Path)
    a = cli.parse_args()
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    counts, raw, text, raster = collect(a.slices.glob("*.pdf"))
    if counts["files"] != 4:
        raise ValueError("Expected 4 single-page PDFs")
    result = {"slices": counts}
    for tag, expected in groups.items():
        data, b, t, p = collect(
            [a.prior_bea] if tag == "prior_bea" else getattr(a, tag).rglob("*.pdf")
        )
        if data["files"] != expected:
            raise ValueError(f"Check {tag} comparator")
        result[tag] = dict(
            **data,
            matching_slices=len(raw & b),
            matching_page_tokens=len(text & t),
            matching_page_pixels=len(raster & p),
        )
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
