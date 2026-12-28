"""Development-only leave-one-row-out control on the six earlier issuer panels.

Use the private root with test-{panel}/layouts and the baseline report/index
folders. This tests the census gap detector and unqualified lookup in isolation.
"""

import hashlib
import json
import sys
from collections import Counter, defaultdict
from copy import deepcopy
from pathlib import Path

from blake3 import blake3

sys.path[:0] = [
    str(Path(__file__).resolve().parents[1]),
    str(Path(__file__).resolve().parents[1] / "forensic_witness"),
]
from forensic_receipts import census, residual  # noqa: E402

ledger = census.ledger


def read(p):
    return json.loads(p.read_bytes())


def evaluate(folder, panels):
    summary = {}
    for panel in panels:
        root = folder / ("test-" + panel)
        result = folder / "revised" / panel
        if not result.exists():
            result = root / "result"
        c = Counter()
        inventory = hashlib.sha256()
        for f in sorted((result / "reports").glob("*.json")):
            inv = read(result / "index" / f.name)
            rep = read(f)
            raw = (root / "layouts" / (f.stem + ".layout.json")).read_bytes()
            doc = json.loads(raw)
            if (
                inv["projection"] != ledger.digest(rep)
                or inv["layout_blake3"] != blake3(raw).hexdigest()
            ):
                raise ValueError("Changed input")
            inventory.update(bytes.fromhex(inv["projection"]))
            index = ledger.build(doc, rep, inv["layout_blake3"])
            if ledger.digest(index) != ledger.digest(inv):
                raise ValueError("Changed index")
            check = Counter()
            first = census.audit(doc, rep, index, check)
            residual.audit(doc, rep, first, check)
            c["original_added_holds"] += check["further_ambiguities"]
            c.update(documents=1, original_unowned=check["missing_interior_rows"])
            grouped = defaultdict(list)
            for row in index["rows"]:
                grouped[census.key(row["label"])].append(row)
            for batch, paper, words in census.sheets(doc, rep, inspect_body=True):
                for table in batch:
                    if not census.local_annual(table):
                        continue
                    rows = table["rows"]
                    for j in range(1, len(rows) - 1):
                        row = rows[j]
                        if all(v is None for v in row["values"]):
                            continue
                        c["interior"] += 1
                        key = census.key(row["label"])
                        trial = dict(table, rows=rows[:j] + rows[j + 1 :])
                        detected = any(
                            name == key and ids == row["label_word_ids"]
                            for name, ids in census.gaps(trial, paper, words)
                        )
                        c["localized"] += int(detected)
                        found = any(
                            name == key and ids == row["label_word_ids"]
                            for name, ids in residual.unowned(trial, paper, words)
                        )
                        c["replay_localized"] += int(found or detected)
                        if len(grouped[key]) != 2:
                            continue
                        # Replay the full gate on every potential false-unique case.
                        deleted = deepcopy(rep)
                        next(x for x in deleted["tables"] if x["id"] == table["id"])["rows"].pop(j)
                        ix = ledger.build(doc, deleted, inv["layout_blake3"])
                        try:
                            remaining = ledger.lookup(ix, row["label"])
                        except ValueError:
                            c["prior_unavailable"] += 1
                            continue
                        c["false_unique"] += 1
                        after = census.audit(doc, deleted, ix, Counter())
                        c["explicit_preserved"] += int(
                            census.lookup(
                                after, row["label"], row_address=remaining["row"]["address"]
                            )
                            == remaining
                        )
                        try:
                            census.lookup(after, row["label"])
                        except ValueError:
                            c["blocked"] += 1
                        else:
                            c["escaped"] += 1
                            a, b = (census.line_of(rows[p], paper.which) for p in (j - 1, j + 1))
                            if a and b and min(b) - max(a) > 2:
                                c["nonadjacent_escape"] += 1
                        later = residual.audit(doc, deleted, after, Counter())
                        c["replay_explicit"] += int(
                            census.lookup(
                                later, row["label"], row_address=remaining["row"]["address"]
                            )
                            == remaining
                        )
                        try:
                            census.lookup(later, row["label"])
                        except ValueError:
                            c["replay_blocked"] += 1
                        else:
                            c["replay_escaped"] += 1
        if inventory.hexdigest() != read(result / "receipt.json")["current"]:
            raise ValueError("Original inventory changed")
        summary[panel] = dict(stats=c, projection=inventory.hexdigest())
        print(panel, dict(c), file=sys.stderr, flush=True)
    return summary


if __name__ == "__main__":
    print(
        json.dumps(
            evaluate(
                Path(sys.argv[1]),
                ("pages", "parallel", "finalpages", "fresh", "replication", "finalfresh"),
            ),
            indent=2,
            sort_keys=True,
        )
    )
