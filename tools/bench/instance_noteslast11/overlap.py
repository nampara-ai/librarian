"""Compare PDF hashes, normalized tokens, and page thumbnails with earlier panels."""

import json
import re
import sys
from pathlib import Path

import pymupdf as pdf

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from record_reserve.frb_overlap import collect  # noqa: E402


def summary(root, sets):
    counts, *sigs = collect((root / "pdfs").glob("*.pdf"))
    if counts["files"] != 4 or counts["pages"] != 8:
        raise ValueError("Source count changed")
    out = {"source": counts}
    for k, n in (("dp", 200), ("parsebench", 1010), ("history", 303)):
        inv, *stored = sets[k]
        if inv["files"] != n:
            raise ValueError((k, inv))
        out[k] = dict(inv)
        for name, test, old in zip(("files", "tokens", "pixels"), sigs, stored, strict=True):
            earlier = {item.hex() if isinstance(item, bytes) else item for item in old}
            out[k]["matching_" + name] = len({v.hex() for v in test} & earlier)
    manifest = json.loads((HERE / "inputs.json").read_bytes())
    prior = """
arb_close arb_fiscal arb_hard arb_locked arb_repeat forensic_final forensic_future
forensic_issuers forensic_review instance_dotrep9 instance_dots9 instance_finalfresh
instance_finalpages instance_fresh instance_header9 instance_headlast9 instance_headrep9
instance_leaders instance_pages instance_parallel instance_replication instance_receipts10
instance_receiptconfirm instance_receiptlast instance_receiptscale instance_receiptguard
instance_filing11 instance_second11 instance_notes11 instance_notesrep11
""".split()
    other = [HERE.parent / name / "inputs.json" for name in prior]
    records = " ".join(f.read_text() for f in other)
    urls = {v["url"] for v in manifest["sources"].values()}
    hashes = {v["sha256"] for v in manifest["sources"].values()}
    ids = {re.search(r"q4cdn[.]com/([0-9]+)/", url)[1] for url in urls}
    out["history"]["matching_publisher_ids"] = sum(i in records for i in ids)
    out["history"]["matching_original_hashes"] = sum(i in records for i in hashes)
    out["history"]["matching_source_urls"] = sum(i in records for i in urls)
    out["history"]["prior_manifests"] = len(prior)
    return out


if __name__ == "__main__":
    pdf.TOOLS.mupdf_display_errors(False)
    pdf.TOOLS.mupdf_display_warnings(False)
    root, dp, parsebench, *past = map(Path, sys.argv[1:])
    groups = dict(
        dp=collect(dp.rglob("*.pdf")),
        parsebench=collect(parsebench.rglob("*.pdf")),
        history=collect(f for d in past for f in d.glob("*.pdf")),
    )
    print(json.dumps(summary(root, groups), sort_keys=True, indent=2))
