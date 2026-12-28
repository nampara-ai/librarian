"""Falsify physical attribution by exchanging labels, values and year evidence."""

import argparse
import json
from collections import Counter, defaultdict
from copy import deepcopy
from itertools import combinations
from pathlib import Path

import ledger
import roll
from forensic_issuers.prepare import norm, require


def rejects(fn, *args):
    try:
        fn(*args)
    except ValueError:
        return True
    return False


def check(doc, report, h, stats):
    index = ledger.build(doc, report, h)
    require(rejects(ledger.build, doc, report, h + "0"), "Layout mismatch admitted")
    stats["wrong_layout_rejected"] += 1
    groups = defaultdict(list)
    for r in index["rows"]:
        groups[r["page"], norm(r["label"])].append(r)
    for matches in groups.values():
        if len(matches) < 2:
            continue
        for r in matches:
            val = ledger.lookup(index, r["label"], row_address=r["address"])
            require(val["row"] == r, "Ambiguous address")
            stats["explicit_lookup"] += 1
            require(rejects(ledger.lookup, index, r["label"]), "Bare name silently selected")
            stats["ambiguous_lookup_refused"] += 1
        for a, b in combinations(matches, 2):
            for j in {c["column"] for c in a["cells"]} & {c["column"] for c in b["cells"]}:
                changed = deepcopy(report)
                tables = {t["id"]: t for t in changed["tables"]}
                ra, rb = (tables[m["table"]]["rows"][m["row"]] for m in (a, b))
                for attr in ("word_ids", "formats", "values"):
                    ra[attr][j], rb[attr][j] = rb[attr][j], ra[attr][j]
                # The amount is still fully source-backed. The record has
                # moved to a different instance of the identical account.
                damaged = ledger.build(doc, changed, h)
                disputed = [
                    c
                    for match in damaged["rows"]
                    if match["address"] in (a["address"], b["address"])
                    for c in match["cells"]
                    if c["column"] == j
                ]
                require(
                    len(disputed) == 2 and all("displaced_label" in c["review"] for c in disputed),
                    "Accepted cross-row swap",
                )
                stats["same_label_exchanges"] += 1
    pages = {p["number"]: p for p in doc["pages"]}
    for t in report["tables"]:
        years, bad = ledger.dates(t, pages[t["header_page"]])
        if len(years) < 2 or bad:
            continue
        twisted = deepcopy(t)
        for name in ("columns", "header_word_ids"):
            twisted[name].reverse()
        require(ledger.dates(twisted, pages[t["header_page"]])[1], "Reversed heading path")
        stats["year_reversals_rejected"] += 1
        if "page_subtotal" not in t:
            continue
        proof = t["page_subtotal"]
        ids = list(dict.fromkeys([a for a, _ in proof["operands"]] + [proof["target"][0]]))
        lookup = {s["id"]: s for s in report["tables"]}
        chain = [lookup[k] for k in ids]
        require(roll.witness(chain, pages) == proof, "Non-reproducible subtotal")
        for j in range(proof["columns"]):
            mutated = deepcopy(chain)
            amounts = mutated[-1]["rows"][proof["target"][1]]["values"]
            amounts[j] = str(-ledger.Decimal(amounts[j]))
            require(roll.witness(mutated, pages) is None, "Signed target change escaped")
            stats["subtotal_sign_mutations_rejected"] += 1


def run(root, layouts, result):
    stats = Counter()
    for n, _, h, d in ledger.reader.load_data(layouts, root / "pdfs"):
        check(d, json.loads((result / "reports" / (n + ".json")).read_bytes()), h, stats)
    return dict(
        stats=stats,
        receipt=ledger.reader.sha(result / "receipt.json"),
        script=ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for k in ("root", "layouts", "result"):
        p.add_argument(k, type=Path)
    print(json.dumps(run(**vars(p.parse_args())), sort_keys=True, indent=2))
