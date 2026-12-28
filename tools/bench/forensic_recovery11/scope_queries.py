"""Scope policy cost on previous publisher panels, using the original keyed boxes."""

import argparse
import json
from collections import Counter
from pathlib import Path

import scope
from blake3 import blake3
from instance_receipts10 import lookup as q

pipeline = scope.pipeline
ledger = pipeline.ledger
sha = ledger.reader.sha


def accepts(doc, idx, label, addr, issuer, scale):
    try:
        result = scope.lookup(doc, idx, label, row_address=addr, issuer=issuer, unit=scale)
    except ValueError:
        return False
    q.require(result["row"]["address"] == addr, "Changed row")
    return True


def test(study, work, native):
    manifest, truth, labels = pipeline.windows.measure.keys(study, work)
    records = {}
    totals = Counter()
    for name, spec in manifest["sources"].items():
        raw = (native / "layouts" / (name + ".layout.json")).read_bytes()
        h = blake3(raw).hexdigest()
        doc = json.loads(raw)
        q.require(
            blake3((work / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == doc["source_blake3"],
            "Wrong input",
        )
        rep = q.read(native / "result/reports" / (name + ".json"))
        q.require(
            rep["source_blake3"] == doc["source_blake3"] and rep["layout_blake3"] == h,
            "Wrong projection",
        )
        idx, _ = pipeline.select(doc, rep, h, Counter())
        after = scope.attach(doc, rep, idx, Counter())
        q.require(after["rows"] == idx["rows"], "Claims changed")
        issuer, unit = spec["entity"], spec["unit"]
        pages = {p["number"]: p["words"] for p in doc["pages"]}
        for pn, words in pages.items():
            c = Counter()
            key = name if len(pages) == 1 else f"{name}@{pn}"
            q.require(truth[key]["source_blake3"] == doc["source_blake3"], "Changed source key")
            rows = [r for r in idx["rows"] if r["page"] == pn]
            for ref, box in zip(truth[key]["rows"], labels[key], strict=True):
                label = ref["label"]
                [printed] = [r for r in rows if q.printed(words, r["label_words"], box, label)]
                addr = printed["address"]
                base = q.probe(idx, pages, spec, pn, ref, box, addr)
                n = base["targets"]
                q.require(base["signed_exact"] == n, "Changed signed amount")
                c.update(targets=n, rows=1, original_scope=base["scoped_exact"])
                if accepts(doc, after, label, addr, issuer, unit):
                    q.require(
                        q.probe(after, pages, spec, pn, ref, box, addr)["scoped_exact"] == n,
                        "Unsupported scope",
                    )
                    c.update(accepted=n, approved_rows=1)
                else:
                    c.update(withheld=n, withheld_rows=1)
                    if scope.NONMONEY.search(label):
                        c.update(label_veto=n)
                if c["rows"] == 1:
                    wrong = "millions" if unit != "millions" else "thousands"
                    q.require(not accepts(doc, after, label, addr, issuer, wrong), "Wrong unit")
                    q.require(
                        not accepts(doc, after, label, addr, issuer + " LP", unit), "Wrong issuer"
                    )
                    c.update(challenges_refused=2)
            records[key] = dict(input=ledger.digest(idx), output=ledger.digest(after), stats=c)
            totals.update(c)
    q.require(records.keys() == truth.keys(), "Incomplete panel")
    return dict(records=records, totals=totals, manifest=ledger.digest(manifest))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("panel", nargs="+", help="study=prepared_folder=native_folder")
    args = parser.parse_args()
    results = {}
    for arg in args.panel:
        k, work, run = arg.split("=", 2)
        q.require(k not in results and k.isalnum(), "Invalid study")
        results[k] = test(k, Path(work), Path(run))
    print(
        json.dumps(
            dict(
                panels=results,
                policy=pipeline.policy(),
                script=sha(Path(__file__)),
                scope=sha(Path(scope.__file__)),
                probe=sha(Path(q.__file__)),
            ),
            indent=2,
            sort_keys=True,
        )
    )
