"""Grade all registered entities in their source filings, using full-file lookup."""

import argparse
import gc
import json
from collections import Counter, defaultdict
from pathlib import Path

import pipeline
from instance_receipts10 import lookup as probe

context = pipeline.windows.context
ledger = context.ledger
measure = pipeline.windows.measure
score = pipeline.windows.score


def one(folder, name, keys, source, manifest, answers, anchors):
    record = measure.read(folder / (name + ".receipt"))
    rep = measure.read(folder / (name + ".report"))
    _, h, doc = context.read_one(folder, name)
    if (
        ledger.reader.sha(folder / "pdfs" / (name + ".pdf")) != source
        or ledger.digest(rep) != record["projection"]
        or record["index"] != ledger.digest(ledger.build(doc, rep, h))
    ):
        raise ValueError("Broken context")
    stats = Counter()
    idx, used = pipeline.select(doc, rep, h, stats)
    pages = {p["number"]: p["words"] for p in doc["pages"]}
    scored = {}
    for k in keys:
        spec = manifest["sources"][k]
        for offset in range(len(spec.get("panels", [None]))):
            pn = spec["page"] + offset
            q = k if k in answers else f"{k}@{offset + 1}"
            words = pages[pn]
            rows = [r for r in idx["rows"] if r["page"] == pn]
            grades = score.grade(answers[q], anchors[q], words, rows)
            checks = Counter()
            for r, box in zip(answers[q]["rows"], anchors[q], strict=True):
                possible = [
                    x for x in rows if probe.printed(words, x["label_words"], box, r["label"])
                ]
                if len(possible) != 1:
                    checks["unaddressable"] += 1
                    continue
                checks.update(probe.probe(idx, pages, spec, pn, r, box, possible[0]["address"]))
            scored[q] = dict(grade=grades, checks=checks)
    return dict(
        source=source,
        pages=len(pages),
        limits=record["limits"],
        input=record["projection"],
        output=ledger.digest(idx),
        selected=sorted(used),
        marked=scored,
    )


def run(study, root, folder):
    policy = pipeline.policy()
    manifest, answers, anchors = measure.keys(study, root)
    by_source = defaultdict(list)
    for k, s in manifest["sources"].items():
        by_source[s["sha256"]].append(k)
    docs = {}
    totals = Counter()
    checks = Counter()
    for source, keys in by_source.items():
        z = one(folder, keys[0], keys, source, manifest, answers, anchors)
        docs[keys[0]] = z
        for m in z["marked"].values():
            totals.update(m["grade"])
            checks.update(m["checks"])
        gc.collect()
    if (
        set(answers) != {k for d in docs.values() for k in d["marked"]}
        or policy != pipeline.policy()
    ):
        raise ValueError("File inventory changed")
    return dict(
        documents=docs,
        counts=totals,
        checks=checks,
        policy=policy,
        manifest=ledger.digest(manifest),
        script=ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study")
    for n in ("root", "folder"):
        parser.add_argument(n, type=Path)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
