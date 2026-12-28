"""Retrospective reconciliation of supplemental tables outside earlier reference boxes."""

import argparse
import json
from collections import Counter
from pathlib import Path

import pymupdf
import score
from arb_locked.prepare import fingerprint, poppler, reference, require
from blake3 import blake3

CASES = {
    "fiscal": ("k006", [377, 452, 522], (703, 752)),
    "hard": ("w005", [370, 452, 524], (561, 601)),
}


def audit(study, root, layouts, result):
    name, cuts, band = CASES[study]
    spec = json.loads((score.ROOT / ("arb_" + study) / "inputs.json").read_bytes())
    prior = json.loads((root / "truth.json").read_bytes())
    require(fingerprint(prior) == spec["lock"], "Changed earlier pages")
    pdf = root / "pdfs" / (name + ".pdf")
    key = prior[name]
    require(blake3(pdf.read_bytes()).hexdigest() == key["source_blake3"], "Unexpected PDF")
    with pymupdf.open(pdf) as pages:
        rows = reference(
            pages[0], dict(cuts=cuts, y=band, years=key["years"], joins={}), *poppler(pdf, 1)
        )
    raw = (layouts / (name + ".layout.json")).read_bytes()
    doc = json.loads(raw)
    report = json.loads((result / "reports" / (name + ".json")).read_bytes())
    index = score.ledger.build(doc, report, blake3(raw).hexdigest())
    require(
        index == json.loads((result / "index" / (name + ".json")).read_bytes()), "Index mismatch"
    )
    require(len(index["corroboration"]) == 1, "Need one complete independent printed balance")
    link = index["corroboration"][0]
    subset = [r for r in index["rows"] if r["table"] == link["table"]]
    source = doc["pages"][0]["words"]
    check = score.grade(dict(rows=rows, years=key["years"]), None, source, subset)
    require(check["emitted"] == check["exact"] == check["targets"], "Signed reference mismatch")
    require(not check["claimed_absent"] and not check["reused"], "Placeholder or reused word")
    c = Counter(
        confirmed_periods=len(link["sums"]),
        omitted_markers=sum(v["omitted_markers"] for v in link["sums"]),
    )
    c.update(check)
    return dict(
        study=study,
        reference=fingerprint(rows),
        counts=c,
        script=score.ledger.reader.sha(Path(__file__)),
        receipt=score.ledger.reader.sha(result / "receipt.json"),
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("study", choices=list(CASES))
    for arg in ["root", "layouts", "result"]:
        p.add_argument(arg, type=Path)
    print(json.dumps(audit(**vars(p.parse_args())), sort_keys=True, indent=2))
