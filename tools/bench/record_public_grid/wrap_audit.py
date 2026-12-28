"""Post-run aggregate diagnostic. Does the ACT label wrap on the original page?"""

import json
from collections import Counter

import fitz
from score import canonical, number

truth = json.load(open("truth.json"))
facts = [f for f in truth["facts"] if f["source"] == "act" and f["field"] == 0]
doc = fitz.open("act.pdf")
words = sorted(doc[0].get_text("words"), key=lambda w: (round(w[1]), w[0]))
amounts = [w for w in words if 588 < w[0] < 675 and 65 < w[1] < 206 and number(w[4]) is not None]
total = {}
for arm in ("rootplus", "candidate"):
    tables = [
        t["cells"]
        for t in json.load(open(arm + "/act.layout.json"))["document"]["elements"]
        if t["role"] == "table"
    ]
    cols = [canonical(c["text"]) for cells in tables for c in cells]
    counter = Counter()
    for f, m in zip(facts, amounts, strict=True):
        first = "".join(canonical(w[4]) for w in words if abs(w[1] - m[1]) < 2 and w[0] < 580)
        full = canonical(f["label"])
        assert full.startswith(first)
        wrap = "wrap" if first != full else "single"
        counter[wrap + "_total"] += 1
        counter[wrap + "_first_cell"] += int(first in cols)
        counter[wrap + "_full_cell"] += int(full in cols)
        if wrap == "wrap":
            for cells in tables:
                for c in cells:
                    if canonical(c["text"]) != first:
                        continue
                    rest = full[len(first) :]
                    fragments = [
                        canonical(v["text"])
                        for v in sorted(cells, key=lambda v: v["row"])
                        if v["row"] > c["row"] and v["col"] == c["col"]
                    ]
                    counter["wrap_rest_next_cells"] += int("".join(fragments).startswith(rest))
    total[arm] = counter
print(json.dumps(total, sort_keys=True))
