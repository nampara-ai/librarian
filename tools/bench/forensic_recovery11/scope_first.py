"""Evaluate the unchanged optional scope API on the registered filing11 output indices."""

import argparse
import json
from collections import Counter
from pathlib import Path

import scope
from blake3 import blake3
from instance_receipts10 import lookup as q

ledger = scope.ledger
sha = ledger.reader.sha
HERE = Path(__file__).resolve().parent
FROZEN = "645ebb81116dc26e7871747e25dcc58f6ece1f509db84643c4c7161fe1d8855e"


def evaluate(work, layouts, indices, baseline):
    q.require(sha(Path(scope.__file__)) == FROZEN, "Scope policy changed")
    spec, truth, labels = scope.pipeline.windows.measure.keys("filing11", work)
    earlier = q.read(baseline)
    records = {}
    totals = Counter()
    for name, s in spec["sources"].items():
        raw = (layouts / (name + ".layout.json")).read_bytes()
        doc = json.loads(raw)
        path = indices / (name + ".json")
        idx = q.read(path)
        q.require(
            blake3(raw).hexdigest() == idx["layout_blake3"]
            and blake3((work / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == doc["source_blake3"]
            == idx["source_blake3"],
            "Unbound input",
        )
        pages = {page["number"]: page["words"] for page in doc["pages"]}
        for pn, words in pages.items():
            key = name if len(pages) == 1 else f"{name}@{pn}"
            q.require(
                sha(path) == earlier["records"][key]["index"]
                and truth[key]["source_blake3"] == idx["source_blake3"],
                "Wrong index",
            )
            stats = Counter()
            for row, box in zip(truth[key]["rows"], labels[key], strict=True):
                [address] = [
                    r["address"]
                    for r in idx["rows"]
                    if r["page"] == pn
                    and q.norm(r["label"]) == q.norm(row["label"])
                    and q.printed(words, r["label_words"], box, row["label"])
                ]
                prior = q.probe(idx, pages, s, pn, row, box, address)
                n = prior["targets"]
                q.require(
                    prior["scoped_exact"] == n == prior["emitted"], "Unexpected initial lookup"
                )
                stats.update(rows=1, targets=n)
                try:
                    hit = scope.lookup(
                        doc,
                        idx,
                        row["label"],
                        issuer=s["entity"],
                        unit=s["unit"],
                        row_address=address,
                    )
                except ValueError as e:
                    if str(e) == "Ineligible monetary context":
                        reason = (
                            "label_veto"
                            if scope.NONMONEY.search(row["label"])
                            else "ineligible_context"
                        )
                    elif str(e) == "Unverified issuer, period or scale":
                        reason = "heading_proof"
                    else:
                        raise
                    stats.update({reason + "_rows": 1, reason + "_amounts": n, "withheld": n})
                else:
                    q.require(
                        hit["row"]["address"] == address and len(hit["row"]["cells"]) == n,
                        "Changed output",
                    )
                    stats.update(accepted=n, accepted_rows=1)
            records[key] = dict(stats=stats, index=sha(path))
            totals.update(stats)
    q.require(
        records.keys() == truth.keys() and totals["rows"] == 248 and totals["targets"] == 648,
        "Incomplete panel",
    )
    return dict(
        records=records,
        totals=totals,
        baseline=sha(baseline),
        script=sha(Path(__file__)),
        probe=sha(Path(q.__file__)),
        manifest=ledger.digest(spec),
        scope=FROZEN,
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for k in ["work", "layouts", "indices", "baseline"]:
        ap.add_argument(k, type=Path)
    print(json.dumps(evaluate(**vars(ap.parse_args())), indent=2, sort_keys=True))
