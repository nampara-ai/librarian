"""Paired evaluation of signed, grounded, physically addressed amounts on private statements."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

import cash
import custody
import leaders
import measure
import score

ledger = custody.ledger
reader = ledger.reader


def sources():
    return {
        Path(k.__file__).name: reader.sha(Path(k.__file__))
        for k in (
            cash,
            custody,
            ledger,
            ledger.annual_rows,
            ledger.spans,
            ledger.roll,
            leaders,
            measure,
            score,
        )
    }


def evaluate(study, root, run):
    manifest, answers, anchors = measure.keys(study, root)
    results = defaultdict(Counter)
    per_doc = {}
    stats = Counter()
    seen = set()
    current = hashlib.sha256()
    improved = hashlib.sha256()
    receipt = measure.read(run / "result" / "receipt.json")
    policy = sources()
    for name, _, h, doc in reader.load_data(run / "layouts", root / "pdfs"):
        raw = (run / "result/reports" / (name + ".json")).read_bytes()
        current.update(hashlib.sha256(raw).digest())
        old = json.loads(raw)
        candidate = cash.propose(doc, old, stats)
        score.require(
            reader.sha(run / "result/reports" / (name + ".json"))
            == hashlib.sha256(ledger.wire(old)).hexdigest(),
            "Baseline mutation",
        )
        branches = {
            "original": ledger.build(doc, old, h),
            "verified": cash.index(doc, candidate, h),
        }
        improved.update(hashlib.sha256(ledger.wire(candidate)).digest())
        per_doc[name] = {}
        for pg in doc["pages"]:
            pn = pg["number"]
            ident = name if name in answers else f"{name}@{pn}"
            score.require(
                ident not in seen and answers[ident]["source_blake3"] == doc["source_blake3"],
                "Wrong source",
            )
            seen.add(ident)
            group = "single" if ident == name else "opening" if pn == 1 else "continuation"
            pairs = {}
            for arm, idx in branches.items():
                rows = [r for r in idx["rows"] if r["page"] == pn]
                tally = score.grade(answers[ident], anchors[ident], pg["words"], rows)
                results[arm + "_" + group].update(tally)
                pairs[arm] = tally
            per_doc[name][group] = {
                a: {k: v for k, v in values.items() if v} for a, values in pairs.items()
            }
            stats["pages_lost"] += int(pairs["verified"]["exact"] < pairs["original"]["exact"])
        for t in candidate["tables"]:
            if "cash_proof" in t:
                per_doc[name]["proof"] = t["cash_proof"]
    score.require(
        seen == answers.keys()
        and current.hexdigest() == receipt["current"]
        and sources() == policy,
        "Unexpected inventory",
    )
    return dict(
        study=study,
        inputs=ledger.digest(manifest),
        base=receipt,
        policy=policy,
        result=improved.hexdigest(),
        counts=results,
        stats=stats,
        documents=per_doc,
        scorer=reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study")
    for s in ("root", "run"):
        parser.add_argument(s, type=Path)
    print(json.dumps(evaluate(**vars(parser.parse_args())), sort_keys=True, indent=2))
