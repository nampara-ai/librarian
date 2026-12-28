"""Development replay of the strict rate veto, with independent cash checks."""

import json
import sys
from collections import Counter
from pathlib import Path

import exchange as ex
from blake3 import blake3
from instance_receipts10 import lookup as q

scope = ex.scope
ledger = scope.ledger


def denied(f, *args, **kwargs):
    try:
        f(*args, **kwargs)
    except ValueError:
        return True
    return False


def run(study, root, native, indices):
    spec, truth, boxes = scope.pipeline.windows.measure.keys(study, root)
    stats = Counter()
    cases = {}
    for name, s in spec["sources"].items():
        layout = (native / "layouts" / (name + ".layout.json")).read_bytes()
        doc = json.loads(layout)
        idx = q.read(indices / (name + ".json"))
        ex.need(
            blake3(layout).hexdigest() == idx["layout_blake3"]
            and blake3((root / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            == idx["source_blake3"]
            == doc["source_blake3"]
        )
        pages = {pg["number"]: pg["words"] for pg in doc["pages"]}
        for pn, words in pages.items():
            k = name if name in truth else f"{name}@{pn}"
            c = Counter()
            for ref, box in zip(truth[k]["rows"], boxes[k], strict=True):
                if not scope.NONMONEY.search(ref["label"]):
                    continue
                row = ex.o.unique(
                    r
                    for r in idx["rows"]
                    if r["page"] == pn and q.printed(words, r["label_words"], box, ref["label"])
                )
                addr = row["address"]
                kw = dict(row_address=addr, issuer=s["entity"], unit=s["unit"])
                args = (doc, idx, row["label"])
                ex.need(denied(scope.lookup, *args, **kw))
                n = sum(v is not None for v in ref["values"])
                c.update(previously_held=n)
                try:
                    ans = ex.lookup(*args, **kw)
                except ValueError:
                    c.update(held=n)
                    continue
                ex.need(
                    ans["row"] == row
                    and q.probe(idx, pages, s, pn, ref, box, addr)["scoped_exact"] == n
                )
                c.update(signed=n, rows=1)
                proof = ans["cash_evidence"]
                c["included" if proof["included_in_movement"] else "separate"] += 1
                values = [
                    tuple(
                        int(v["value"])
                        for v in ex.o.unique(r for r in idx["rows"] if r["address"] == a)["cells"]
                    )
                    for a in proof["addresses"]
                ]
                for i, vector in enumerate(values):
                    for j in range(len(vector)):
                        bad = list(values)
                        bad[i] = tuple(v + int(t == j) for t, v in enumerate(vector))
                        ex.need(denied(ex.validate, bad, proof["included_in_movement"]))
                        c["mutations_denied"] += 1
                ex.need(denied(ex.validate, values, not proof["included_in_movement"]))
                ex.need(denied(ex.lookup, *args, **dict(kw, issuer=s["entity"] + " LP")))
                ex.need(denied(ex.lookup, *args, **dict(kw, unit="trillions")))
                c["other_denied"] += 3
            if c:
                cases[k] = dict(counts=c, index=ledger.digest(idx))
                stats.update(c)
    return dict(manifest=ledger.digest(spec), cases=cases, counts=stats)


if __name__ == "__main__":
    panels = {}
    for arg in sys.argv[1:]:
        tag, *paths = arg.split("=")
        panels[tag] = run(tag, *map(Path, paths))
    sha = ledger.reader.sha
    print(
        json.dumps(
            dict(policy=sha(Path(ex.__file__)), script=sha(Path(__file__)), panels=panels),
            indent=2,
            sort_keys=True,
        )
    )
