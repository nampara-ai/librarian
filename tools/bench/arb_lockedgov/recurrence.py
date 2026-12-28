"""Measure repeated published facts across independent releases without any predictions."""

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

from transactions import MANIFEST, account, check, digest, fold

PRIOR = "4de945ddb59f74e7b096a8cc92f70d22f3308f1806dcf67dd0fda318dc11950c"


def facts(root, expected):
    key = json.loads((root / "truth.json").read_bytes())
    check(digest(key) == expected, "Wrong source labels")
    for doc in key.values():
        if doc["family"] != "investment":
            continue
        for ordinal, (name, row) in enumerate(doc["rows"], doc["first_line"]):
            for path, value in zip(doc["columns"], row, strict=True):
                if value is not None:
                    yield doc["date"], (ordinal, account(name), fold(path)), value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("new", type=Path)
    parser.add_argument("prior", type=Path)
    args = parser.parse_args()
    prior = defaultdict(set)
    for _, key, value in facts(args.prior, PRIOR):
        prior[key].add(value)
    current = json.loads(MANIFEST.read_bytes())["answers"]
    totals = defaultdict(Counter)
    for date, key, value in facts(args.new, current):
        if key not in prior:
            category = "unseen_owner_path"
        elif value in prior[key]:
            category = "same_fact"
        else:
            category = "different_amount"
        for bucket in ("all", date):
            totals[bucket][category] += 1
            totals[bucket]["targets"] += 1
    print(json.dumps(dict(prior=PRIOR, current=current, totals=totals), sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
