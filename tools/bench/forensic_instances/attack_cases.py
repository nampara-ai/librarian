"""Test omission safety inside the fixed arithmetic and leader algorithms.

Edits to projections and word streams are deliberate interventions in memory.
These controls do not contribute to PDF scores.
"""

import argparse
import json
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path
from statistics import median

import leaders
import ledger
from forensic_issuers.prepare import require


def continuity(doc, report):
    checks = Counter()
    for table in report["tables"]:
        if "balanced_continuation" not in table["review"]:
            continue
        proof = table["page_subtotal"]
        # Exercise the period decision again with original word evidence.
        tables = {t["id"]: t for t in report["tables"]}
        chain = [
            tables[k]
            for k in dict.fromkeys([a for a, _ in proof["operands"]] + [proof["target"][0]])
        ]
        pages = {q["number"]: q for q in doc["pages"]}
        require(ledger.roll.witness(chain, pages) == proof, "Missing witness")
        for k, r in [*proof["operands"], proof["target"]]:
            for j, v in enumerate(tables[k]["rows"][r]["values"]):
                if v is None:
                    continue
                changed = deepcopy(chain)
                row = next(q for q in changed if q["id"] == k)["rows"][r]
                step = Decimal(1).scaleb(Decimal(v).as_tuple().exponent)
                row["values"][j] = str(Decimal(v) + step)
                require(ledger.roll.witness(changed, pages) is None, "Accepted changed last place")
                checks["changed_last_place"] += 1
        for j in range(proof["columns"] - 1):
            changed = deepcopy(chain)
            for row in changed[-1]["rows"]:
                for field in ("values", "formats", "word_ids"):
                    a = row[field]
                    a[j], a[j + 1] = a[j + 1], a[j]
            require(ledger.roll.witness(changed, pages) is None, "Accepted period swap")
            checks["swapped_periods"] += 1
        # A colluding pair of edits illustrates the limit of addition.
        changed = deepcopy(chain)
        pos = [
            row for row in changed[-1]["rows"][: proof["target"][1]] if row["values"][0] is not None
        ]
        if len(pos) >= 2:
            for row, offset in zip(pos[:2], (1, -1), strict=True):
                row["values"][0] = str(Decimal(row["values"][0]) + offset)
            checks["offsetting_pair_survives_arithmetic"] += int(
                ledger.roll.witness(changed, pages) == proof
            )
            altered = deepcopy(report)
            altered["tables"] = [
                next((v for v in changed if v["id"] == t["id"]), t) for t in altered["tables"]
            ]
            try:
                ledger.reader.verified(doc, altered)
            except ValueError:
                checks["offsetting_pair_blocked_by_source"] += 1
            else:
                raise ValueError("Word evidence accepted edited pair")
    return checks


def phantom(doc, report):
    stats = Counter(pages=1)
    if len(report["tables"]) != 1 or report["withheld"] or len(doc["pages"]) != 1:
        return stats
    trial = deepcopy(report)
    trial["withheld"] = trial["tables"]
    trial["tables"] = []
    t = trial["withheld"][0]
    t["review"].append("incomplete_heading")
    t["header_word_ids"].insert(0, [])
    t["columns"].insert(0, [])
    xs = []
    page = doc["pages"][0]
    for row in t["rows"]:
        labels = row["label_word_ids"]
        word = page["words"][labels[-1]]
        ids = []
        if len(labels) > 1 and leaders.LEADER.fullmatch(word["text"]):
            xs.append(ledger.point(word)[0])
            ids.append(labels.pop())
            row["label"] = ledger.reader.bound(page, labels)
        row["word_ids"].insert(0, ids)
        row["values"].insert(0, None)
        row["formats"].insert(0, None)
    if len(xs) < 3:
        return stats
    stats["injected"] = 1
    t["positions"].insert(0, median(xs))
    output = leaders.revise(doc, trial, Counter())
    if output is trial:
        stats["abstained"] = 1
        return stats

    def owner(data):
        return [
            (t["columns"], [(r["label_word_ids"], r["values"], r["word_ids"]) for r in t["rows"]])
            for t in data["tables"]
        ]

    require(owner(output) == owner(report), "Different owner after injected leader")
    stats["restored_projection"] = 1
    stats["restored_amounts"] = sum(v is not None for r in t["rows"] for v in r["values"])
    return stats


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["continuity", "phantom"])
    for key in ("root", "trial", "result"):
        parser.add_argument(key, type=Path)
    a = parser.parse_args()
    total = Counter()
    for name, _, h, doc in ledger.reader.load_data(a.trial / "layouts", a.root / "pdfs"):
        report = json.loads((a.result / "reports" / (name + ".json")).read_bytes())
        require(
            ledger.build(doc, report, h)
            == json.loads((a.result / "index" / (name + ".json")).read_bytes()),
            "Index mismatch",
        )
        total.update((continuity if a.mode == "continuity" else phantom)(doc, report))
    print(
        json.dumps(
            dict(
                stats=total,
                script=ledger.reader.sha(Path(__file__)),
                base=ledger.reader.sha(a.result / "receipt.json"),
            ),
            indent=2,
            sort_keys=True,
        )
    )
