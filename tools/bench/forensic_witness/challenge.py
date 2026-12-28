"""Run adversarial pairings and numeric interventions on unmodified private inputs."""

import argparse
import hashlib
import json
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from itertools import permutations
from pathlib import Path

import cash
import trial

ledger = cash.ledger


def run(sources):
    stats = Counter()
    inputs = []
    baselines = []
    for root, folder in sources:
        package = trial.measure.read(folder / "result/receipt.json")
        baseline = hashlib.sha256()
        for name, _, h, doc in ledger.reader.load_data(folder / "layouts", root / "pdfs"):
            rep = trial.measure.read(folder / "result/reports" / (name + ".json"))
            baseline.update(bytes.fromhex(ledger.digest(rep)))
            ledger.build(doc, rep, h)
            if len(doc["pages"]) != 2:
                raise ValueError("Two-page studies only")
            inputs.append((doc, rep))
        if baseline.hexdigest() != package["current"]:
            raise ValueError("Report inventory changed")
        baselines.append(baseline.hexdigest())
    for doc, rep in inputs:
        stats["originals"] += 1
        revised = cash.stitch(doc, rep, Counter())
        for other, alt in inputs:
            if other is doc:
                continue
            if doc["source_blake3"] == other["source_blake3"]:
                raise ValueError("Duplicated source")
            # Deliberately bypass file identity to test the downstream evidence in isolation.
            hybrid = dict(doc, pages=[doc["pages"][0], other["pages"][1]])
            malformed = dict(rep)
            for key in ("tables", "withheld"):
                malformed[key] = [t for t in rep[key] if t["page"] == 1] + [
                    t for t in alt[key] if t["page"] == 2
                ]
            attempt = cash.stitch(hybrid, malformed, Counter())
            stats["unrelated_pairs"] += 1
            stats["unrelated_admitted"] += int(attempt is not malformed)
        if revised is rep:
            stats["abstained"] += 1
            continue
        stats["proved"] += 1
        pages = {p["number"]: p for p in doc["pages"]}
        first, second = revised["tables"]
        years, bad = ledger.dates(first, pages[1])
        left = cash.stamp(first["rows"], 1)
        right = cash.stamp(second["rows"], 2)
        proof = second["cash_proof"]
        if bad or proof != cash.witness(left, right, years, pages):
            raise ValueError("Proof changed")
        for perm in permutations(range(len(years))):
            if list(perm) == list(range(len(years))):
                continue
            changed = deepcopy(right)
            for row in changed:
                for key in ("word_ids", "values", "formats"):
                    row[key] = [row[key][j] for j in perm]
            stats["swapped_lanes"] += 1
            stats["swaps_admitted"] += int(cash.witness(left, changed, years, pages) is not None)
        target = right[proof["closing"]]
        for j, v in enumerate(target["values"]):
            original = Decimal(v)
            for edit in (original + Decimal(1).scaleb(original.as_tuple().exponent), -original):
                if edit == original:
                    continue
                target["values"][j] = str(edit)
                stats["changed_closings"] += 1
                stats["closing_admitted"] += int(
                    cash.witness(left, right, years, pages) is not None
                )
                target["values"][j] = v
    return dict(
        stats=stats,
        projections=baselines,
        policy=trial.sources(),
        script=ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--pair", nargs=2, action="append", required=True, type=Path)
    print(json.dumps(run(ap.parse_args().pair), sort_keys=True, indent=2))
