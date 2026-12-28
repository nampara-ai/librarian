"""Compare old and new projections using the same physical ownership contract."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

import score


def comparison(study, root, trial, result):
    def read(p):
        return json.loads(p.read_bytes())

    keys = read(root / "truth.json")
    anchors = read(root / "label_boxes.json")
    contract = read(score.ROOT / ("instance_" + study) / "inputs.json")
    old = read(trial / "arb" / "cert.json")
    require = score.require
    require(
        score.fingerprint(keys) == contract.get("lock", contract.get("truth")), "Reference mismatch"
    )
    require(
        score.fingerprint(anchors) == contract.get("label_lock", contract.get("label_boxes")),
        "Row anchor mismatch",
    )
    receipt = read(result / "receipt.json")
    require(old["checked"] == receipt["prior"], "Prior digest differs")
    seen = set()
    hashes = [hashlib.sha256(), hashlib.sha256()]
    totals = defaultdict(Counter)
    for name, _, h, doc in score.ledger.reader.load_data(trial / "layouts", root / "pdfs"):
        reports = []
        for folder, hash_obj in zip(
            [trial / "arb" / "checked", result / "reports"], hashes, strict=True
        ):
            raw = (folder / (name + ".json")).read_bytes()
            hash_obj.update(hashlib.sha256(raw).digest())
            reports.append(score.ledger.build(doc, json.loads(raw), h))
        for page in doc["pages"]:
            pn = page["number"]
            ident = name if name in keys else f"{name}@{pn}"
            require(
                ident not in seen and keys[ident]["source_blake3"] == doc["source_blake3"],
                "Unexpected source",
            )
            seen.add(ident)
            group = "issuer" if ident == name else "opening" if pn == 1 else "continuation"
            tallies = []
            for report in reports:
                rows = [r for r in report["rows"] if r["page"] == pn]
                tally = score.grade(keys[ident], anchors[ident], page["words"], rows)
                tallies.append(tally)
            prior, current = tallies
            c = totals[group]
            c.update(
                pages=1,
                targets=prior["targets"],
                prior=prior["exact"],
                current=current["exact"],
                previous_repeated=prior["repeated_exact"],
                current_repeated=current["repeated_exact"],
                repeated=prior["repeated"],
                signed_negative=prior["negative"],
                prior_negative=prior["negative_exact"],
                current_negative=current["negative_exact"],
                pages_gained=int(current["exact"] > prior["exact"]),
                pages_lost=int(current["exact"] < prior["exact"]),
            )
    require(seen == keys.keys(), "Incomplete key set")
    require(
        [h.hexdigest() for h in hashes] == [receipt["prior"], receipt["current"]], "Altered outputs"
    )
    return dict(
        counts=totals,
        base=old["checked"],
        candidate=receipt["current"],
        script=score.ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study")
    for k in ("root", "trial", "result"):
        parser.add_argument(k, type=Path)
    print(json.dumps(comparison(**vars(parser.parse_args())), sort_keys=True, indent=2))
