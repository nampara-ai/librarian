"""Bind every paired result and compare the combined API with the separate trials."""

import argparse
import json
from collections import Counter
from pathlib import Path

import owner_trial as t
from forensic_recovery11 import review

q, ledger = t.q, t.ledger
sha = ledger.reader.sha
need = review.owner11.need


def run(tag, work, native, data):

    source = data / (tag + "-expanded.json")
    initial = q.read(source)
    replay = data / (tag + "-revisit.json")
    reference = q.read(replay)
    spec = q.read(
        Path(__file__).resolve().parents[1] / ("instance_" + initial["study"]) / "inputs.json"
    )
    truth = q.read(work / "truth.json")
    need(q.fingerprint(truth) == spec["truth"])
    counts = Counter()
    for name, meta in initial["cases"].items():
        pdf = work / "pdfs" / (name + ".pdf")
        layout = native / "layouts" / (name + ".layout.json")
        report = native / "result/reports" / (name + ".json")
        params = dict(
            source_digest=meta["source"],
            layout_digest=meta["layout"],
            projection_digest=meta["projection"],
        )
        s = spec["sources"][name]
        correct = review.prepare(pdf, layout, report, **params)
        for key in params:
            try:
                review.prepare(pdf, layout, report, **dict(params, **{key: "0" * 64}))
            except ValueError:
                counts["input_rejected"] += 1
            else:
                raise ValueError("Digest disagreement accepted")
        doc = q.read(layout)
        idx, _ = t.reader.select(doc, q.read(report), meta["layout"], Counter(), pdf)
        words = doc["pages"][1]["words"]
        proofs = []
        for ref, box in zip(truth[name]["rows"], truth[name]["label_boxes"], strict=True):
            r = review.owner11.unique(
                x
                for x in idx["rows"]
                if x["page"] == 2 and q.printed(words, x["label_words"], box, ref["label"])
            )
            request = dict(
                issuer=s["entity"], role=s["scope"], unit=s["unit"], row_address=r["address"]
            )
            result = correct(r["label"], **request)
            need(result["view"] == meta["view"])
            n = len(ref["values"])
            counts.update(rows=1, targets=n)
            counts[result["status"]] += n
            if result["status"] == "withheld":
                need(not {"proof", "candidate", "record"}.intersection(result))
            else:
                record = result["candidate"] if result["status"] == "review" else result["record"]
                need(("candidate" in result) != ("record" in result))
                proofs.append(ledger.digest([result["proof"], record]))
                # Client-side mutation must never change the next answer.
                record["cells"].clear()
                need(ledger.digest(correct(r["label"], **request)) != ledger.digest(result))
                counts["copy_checks"] += 1
            for wrong in (
                dict(role="parent" if s["scope"] == "consolidated" else "consolidated"),
                dict(unit="trillions"),
                dict(issuer="Unrelated Entity Inc."),
                dict(row_address="0" * 64),
            ):
                rejected = correct(r["label"], **dict(request, **wrong))
                need(
                    rejected["status"] == "withheld"
                    and not {"candidate", "record", "proof"}.intersection(rejected)
                )
                counts["wrong_request_refused"] += 1
        need(proofs == reference["cases"][name]["proofs"])
    return dict(counts=counts, source=sha(source), reference=sha(replay))


if __name__ == "__main__":
    outputs = {}
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--receipts",
        type=Path,
        default=Path(__file__).resolve().parents[3] / "review/records/recovery11",
    )
    parser.add_argument("panel", nargs="+")
    options = parser.parse_args()
    for arg in options.panel:
        name, work, native = arg.split("=")
        outputs[name] = run(name, Path(work), Path(native), options.receipts)
    print(
        json.dumps(
            dict(panels=outputs, script=sha(Path(__file__)), policy=sha(Path(review.__file__))),
            indent=2,
            sort_keys=True,
        )
    )
