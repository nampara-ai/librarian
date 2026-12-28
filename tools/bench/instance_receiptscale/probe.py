"""Run paired net income lookups against source-registered standalone unit lines."""

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_receipts import pipeline  # noqa: E402
from instance_receipts10 import lookup as q  # noqa: E402
from prepare import HERE, anchors, fingerprint, require  # noqa: E402

ledger = pipeline.ledger


def caption(words, ids, box, text):
    found = [i for i in ids if q.inside(words[i], box)]
    found.sort(key=lambda i: words[i]["bbox"]["x"])
    return all(words[i].get("origin") == "native" for i in found) and q.printed(
        words, found, box, text
    )


def test(idx, words, s, row, label):
    counts = q.probe(idx, {1: words}, s, 1, row, label, None)
    counts["physical_issuer"] = 0
    counts["physical_scale"] = 0
    counts["physical_scoped"] = 0
    if not counts["released"]:
        return counts
    t = pipeline.lookup(idx, row["label"])["scope"]
    ids = t["context_word_ids"]
    counts["physical_issuer"] = int(
        counts["issuer_verified"] and caption(words, ids, s["anchors"]["title"], s["entity"])
    )
    counts["physical_scale"] = int(
        counts["scale_verified"] and caption(words, ids, s["anchors"]["scale"], "In " + s["unit"])
    )
    if counts["physical_issuer"] and counts["physical_scale"]:
        counts["physical_scoped"] = counts["scoped_exact"]
    return counts


def run(root, native):
    spec = q.read(HERE / "inputs.json")
    require(pipeline.policy() == spec["policy"], "Reader changed")
    truth, labels = (q.read(root / (key + ".json")) for key in ("truth", "label_boxes"))
    require(
        fingerprint(truth) == spec["truth"] and fingerprint(labels) == spec["label_boxes"],
        "Unbound reference",
    )
    if (native / "start.log").read_bytes() != (native / "complete.log").read_bytes():
        raise ValueError("Native stage incomplete")
    binaries = [line.split()[0] for line in (native / "complete.log").read_text().splitlines()[:3]]
    raw = hashlib.sha256()
    details = {}
    count = {"incoming": Counter(), "selected": Counter()}
    for key, _, h, doc in ledger.reader.load_data(native / "layouts", root / "pdfs"):
        s = spec["sources"][key]
        require(
            key not in details and doc["source_blake3"] == truth[key]["source_blake3"],
            "Wrong source",
        )
        require(anchors(root / "pdfs" / (key + ".pdf"), s) == s["anchors"], "Caption mismatch")
        rep = q.read(native / "result/reports" / (key + ".json"))
        require(
            rep["layout_blake3"] == h and rep["source_blake3"] == doc["source_blake3"],
            "Wrong native report",
        )
        raw.update(bytes.fromhex(ledger.digest(rep)))
        base = ledger.build(doc, rep, h)
        candidate, _ = pipeline.select(doc, rep, h, Counter())
        [row] = truth[key]["rows"]
        [label] = labels[key]
        [page] = doc["pages"]
        require(row["label"] == "Net income" and len(row["values"]) == 3, "Wrong query")
        details[key] = dict(source=doc["source_blake3"], layout=h, original=s["sha256"])
        for arm, idx in (("incoming", base), ("selected", candidate)):
            result = test(idx, page["words"], s, row, label)
            details[key][arm] = dict(index=ledger.digest(idx), stats=result)
            count[arm].update(result)
    require(
        raw.hexdigest() == q.read(native / "result/receipt.json")["current"]
        and details.keys() == spec["sources"].keys()
        and pipeline.policy() == spec["policy"],
        "Study changed",
    )
    return dict(
        manifest=q.digest(HERE / "inputs.json"),
        registration=q.digest(HERE / "SOURCE.sha256"),
        policy=spec["policy"],
        projection=raw.hexdigest(),
        native_sha256=dict(zip(["parser", "pdfium", "records"], binaries, strict=True)),
        details=details,
        counts=count,
    )


if __name__ == "__main__":
    print(json.dumps(run(*map(Path, sys.argv[1:])), sort_keys=True, indent=2))
