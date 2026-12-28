"""Read a complete layout after erasing all tables. Score separately against printed keys."""

import json
import sys
from collections import Counter
from pathlib import Path

import reader11 as reader
import scope_extra
from instance_receipts10 import lookup as q

ledger = reader.ledger
score = reader.pipeline.windows.score
base = Path(__file__).resolve().parents[1]
negatives = base / "instance_second11/negative.json"


def run(root, positive, negative, indices):
    spec, truth, boxes = reader.pipeline.windows.measure.keys("second11", root / "study")
    controls = q.read(negatives)["controls"]
    totals = Counter()
    stats = {}
    witnesses = {}
    for path, work, keys in (
        (positive, "study", spec["sources"]),
        (negative, "negative", controls),
    ):
        for name, _, h, doc in ledger.reader.load_data(path / "layouts", root / work / "pdfs"):
            [page] = doc["pages"]
            words = page["words"]
            # Supply zero proposal information to the reader on both arms.
            view = reader.absent.audit(doc, dict(rows=[], tables={}), Counter())
            if view["rows"] or view["tables"]:
                raise ValueError("Detector asserted a fact")
            rows = view.get("unassigned_rows", [])
            spec_row = keys[name]
            reference = spec_row if work == "negative" else truth[name]
            q.require(doc["source_blake3"] == reference["source_blake3"], "Unbound input")
            c = Counter(locations=len(rows))
            witnesses[name] = dict(source=doc["source_blake3"], layout=h, view=ledger.digest(view))
            if work == "negative":
                c.update(false_alarms=len(rows), negative_pages=1)
            else:
                idx = q.read(indices / (name + ".json"))
                q.require(
                    idx["layout_blake3"] == h and doc["source_blake3"] == idx["source_blake3"],
                    "Unbound index",
                )
                witnesses[name]["index"] = ledger.digest(idx)
                for r, box in zip(reference["rows"], boxes[name], strict=True):
                    target = sum(v is not None for v in r["values"])
                    c.update(rows=1, targets=target)
                    hit = [x for x in rows if q.printed(words, x["label_words"], box, r["label"])]
                    if len(hit) == 1:
                        c["located"] += 1
                        for v, b in zip(r["values"], r["boxes"], strict=True):
                            if v is not None:
                                c["physical_group"] += int(
                                    sum(score.supported(words, g, b, v) for g in hit[0]["groups"])
                                    == 1
                                )
                    # Normal and strict API measurements use intact indices.
                    matched = [
                        x
                        for x in idx["rows"]
                        if q.printed(words, x["label_words"], box, r["label"])
                    ]
                    if len(matched) != 1:
                        continue
                    for tag, check in (("strict", reader.monetary), ("extra", scope_extra.lookup)):
                        try:
                            a = check(
                                doc,
                                idx,
                                r["label"],
                                issuer=spec_row["entity"],
                                unit=spec_row["unit"],
                                row_address=matched[0]["address"],
                            )
                        except ValueError:
                            continue
                        if a["row"] != matched[0]:
                            raise ValueError("Unexpected answer")
                        c[tag] += len(a["row"]["cells"])
                c["other_locations"] += len(rows) - c["located"]
            totals.update(c)
            stats[name] = c
    q.require(set(stats) == set(spec["sources"]) | set(controls), "Missing case")
    return dict(
        policy=reader.policy(),
        script=ledger.reader.sha(Path(__file__)),
        scope_extra=ledger.reader.sha(Path(scope_extra.__file__)),
        controls=ledger.reader.sha(negatives),
        manifest=ledger.digest(spec),
        cases=stats,
        totals=totals,
        witnesses=witnesses,
    )


if __name__ == "__main__":
    print(json.dumps(run(*map(Path, sys.argv[1:])), indent=2, sort_keys=True))
