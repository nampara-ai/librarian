"""Preserve two complete negative-control pages from the same publisher source."""

import hashlib
import json
import re
import sys
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

sys.path.insert(0, str(MANIFEST.parents[1]))
from instance_pages.prepare import poppler, render  # noqa: E402


def build(study, negative):
    spec = json.loads(MANIFEST.read_bytes())["sources"]["w2"]
    source = study / "raw/w2.pdf"
    require(hashlib.sha256(source.read_bytes()).hexdigest() == spec["sha256"], "Changed source")
    target = negative / "pdfs"
    target.mkdir(parents=True, exist_ok=False)
    out = {}
    for key, page, kind, expected in (("n0", 72, "index", 4), ("n1", 87, "prose", 1)):
        path = target / (key + ".pdf")
        with pdf.open(source) as doc, pdf.open() as dest:
            dest.insert_pdf(doc, from_page=page - 1, to_page=page - 1, links=False)
            dest.save(path, garbage=2, deflate=True, no_new_id=True)
            words = doc[page - 1].get_text("words")
        raster = render(source, page)
        require(raster == render(path, 1), "Raster change")
        with pdf.open(path) as doc:
            require(words == doc[0].get_text("words"), "Word change")
        text = poppler(path, 1)[0]
        require(text == poppler(source, page)[0], "Text change")
        plain = "".join(text).casefold()
        require(
            "2025,2024,and2023" in plain and plain.count("2025,2024,and2023") == expected,
            "Period count",
        )
        require(("statementsofcashflows" in plain) == (kind == "index"), "Financial caption")
        require(not re.search(r"[$%]|(?<!\d)\d{1,3},\d{3}(?!\d)", plain), "Inspect units")
        out[key] = dict(
            kind=kind,
            page=page,
            source_blake3=blake3(path.read_bytes()).hexdigest(),
            raster_sha256=raster,
            printed_year_triples=expected,
            word_hash=fingerprint(words),
            financial_rows=0,
        )
    return dict(original_sha256=spec["sha256"], controls=out)


if __name__ == "__main__":
    study, negative = map(Path, sys.argv[1:])
    print(json.dumps(build(study, negative), sort_keys=True, indent=2))
