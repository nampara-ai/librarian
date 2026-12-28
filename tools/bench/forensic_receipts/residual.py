"""Separate follow-up. Check lines across intervening section captions for lookup ambiguity."""

from copy import deepcopy
from itertools import pairwise

from forensic_receipts import census
from forensic_witness.cash import parts


def unowned(table, paper, words):
    """Locate unassigned native evidence inside one annual grid. Produce no amounts."""
    if not census.local_annual(table) or len(table["rows"]) < 2:
        return
    edges = census.annual.lanes(table, words)
    if not edges:
        return
    occupied = {
        i
        for r in table["rows"]
        for g in (r["label_word_ids"], r["ordinal_word_ids"], *r["word_ids"])
        for i in g
    }
    occupied.update(i for g in table["held_word_ids"] for i in g)
    positions = [census.line_of(row, paper.which) for row in table["rows"]]
    if any(not a or not b or max(a) >= min(b) for a, b in pairwise(positions)):
        return
    for a, b in pairwise(positions):
        for ln in range(max(a) + 1, min(b)):
            line = paper.lines[ln]
            if any(w.i in occupied or paper.words[w.i].get("origin") != "native" for w in line):
                continue
            candidate = parts(line, edges)
            if not candidate:
                continue
            stub, cells = candidate
            label = census.p.text(stub)
            if not any(c.isalpha() for c in label) or census.PERIOD.search(label):
                continue
            if sum(v is not None for _, v, _ in cells) >= 2:
                yield census.key(label), census.p.ids(stub)


def audit(doc, report, index, stats):
    """Apply after the original census audit. Require address on additional collisions."""
    live = {census.key(row["label"]) for row in index["rows"]}
    result = index
    for batch, paper, words in census.sheets(doc, report, inspect_body=True):
        for t in batch:
            for name, ids in unowned(t, paper, words):
                if name not in live or name in result.get("unresolved_accounts", {}):
                    continue
                if result is index:
                    result = deepcopy(index)
                result.setdefault("unresolved_accounts", {})[name] = [[t["page"], ids]]
                stats["further_ambiguities"] += 1
    return result
