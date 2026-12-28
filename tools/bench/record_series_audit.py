"""Post hoc diagnostic. Never replace or modify the scored records output.

Given the prepared Federal Reserve reference and one directory of records,
compare the independent scalar experiment to the numeric projection.
Only combine observations by exact source cell. Flag disagreements.
"""

import argparse
import copy
import json
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from record_inventory import inventory
from record_observations import export
from record_reserve import frb_records


def compare(ref, report):
    tables = copy.deepcopy(report["tables"])
    dest = {(t["page"], t["element"], row["row"]): row for t in tables for row in t["records"]}
    before, prior = frb_records.compare(ref, tables)
    counts = Counter(original_hits=before["exact"])
    claims = list(frb_records.predictions(tables))
    counts["original_claims"] = sum(len(fields) for _, fields in claims)
    for obs in export(report)["observations"]:
        row = dest[obs["page"], obs["element"], obs["row"]]
        if row.get("label_col") not in (None, obs["label_col"]):
            raise ValueError("Incompatible label")
        existing = [f for f in row["figures"] if f["col"] == obs["col"]]
        if existing:
            counts["overlap"] += 1
            if len(existing) != 1 or Decimal(existing[0]["decimal"]) != Decimal(obs["decimal"]):
                counts["disagreement"] += 1
            continue
        row["label_col"] = obs["label_col"]
        row["figures"].append({"col": obs["col"], "decimal": obs["decimal"]})
        counts["additional_claims"] += 1
    after, new = frb_records.compare(ref, tables)
    counts.update(
        targets=after["exact_n"],
        hits=after["exact"],
        lost=(prior["exact"] - new["exact"]).total(),
        gained=(new["exact"] - prior["exact"]).total(),
        unassigned=after["unassigned"],
        wrong=after["wrong"],
        multiple=after["multiple"],
        opposite_sign=after["opposite_sign"],
    )
    counts["additional_without_exact_hit"] = counts["additional_claims"] - counts["gained"]
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("truth", type=Path)
    parser.add_argument("reports", type=Path)
    args = parser.parse_args()
    truth = json.loads(args.truth.read_bytes())
    if frb_records.fingerprint(truth) != frb_records.TRUTH:
        raise ValueError("Frozen reference changed")
    totals = defaultdict(Counter)
    raw = defaultdict(lambda: defaultdict(Counter))
    for key, ref in truth.items():
        data = json.loads((args.reports / (key + ".json")).read_bytes())
        result = compare(ref, data)
        for family in ("all", ref["family"]):
            totals[family].update(result)
            inventory(data, raw[family])
    print(json.dumps({"posthoc": totals, "inventory": raw}, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
