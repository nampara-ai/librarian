"""Check conjunction of visible-key, physical-address and emitted-figure evidence.

This supplementary diagnostic uses the same fixed reference fields as the pair
check. It never filters predictions to resolve ambiguous keys. The additional
filtered measurement deliberately simulates a lossy downstream consumer.
"""

import argparse
import json
from collections import Counter
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_peer as peer
from record_external_blind import verified
from record_external_cached import overlap, projection
from record_external_errors import GROUPS
from record_external_pair import physical


def emitted(rows):
    """Consumer taking only declared first labels and machine-readable amounts."""
    for row in rows:
        if not row["declared_label"]:
            continue
        for slot, (_, path) in row["fields"].items():
            col = row["cells"][slot]["col"]
            for figure in row["attempted"].get(col, []):
                yield row["label"], row["section"], tuple(path), Decimal(figure["decimal"])


def check(tables, facts):
    rows = primary.index(tables[0]) if len(tables) == 1 else []
    raw, logical = peer.measure(facts, peer.librarian(tables))
    reduced, subset = peer.measure(facts, emitted(rows))
    _, strict, figures = physical(tables, facts)
    together = logical & figures
    supported = {i for i in together if rows[facts[i]["row"]]["declared_label"]}
    return Counter(
        required=len(facts),
        tables=1,
        logical=len(logical),
        logical_wrong=raw["different_value"],
        physical=len(strict),
        physical_figure=len(figures),
        logical_without_position=len(logical - strict),
        position_without_figure=len((logical & strict) - figures),
        figure_without_label=len(together - supported),
        supported=len(supported),
        all_supported=len(supported) == len(facts),
        subset_only_match=len(subset - logical),
        subset_matched=len(subset),
        subset_wrong=reduced["different_value"],
    ), supported


def group_result(group, work, readers):
    GROUPS[group].register()
    root = work / group
    facts = primary.checked(root, group)
    names = sorted(facts)
    receipts = verified(root, names)
    sums = {k: Counter() for k in ("first", "second", "overlap")}
    for name, (_, layout, digest, source) in zip(names, receipts, strict=True):
        ids = []
        for key, reader in readers.items():
            stats, paired = check(projection(reader, layout, digest, source), facts[name])
            sums[key].update(stats)
            ids.append(paired)
        sums["overlap"].update(overlap(*ids, len(facts[name])))
    return sums


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--first", type=Path, required=True)
    p.add_argument("--second", type=Path, required=True)
    args = p.parse_args()
    readers = {"first": args.first, "second": args.second}

    def pins():
        return {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}

    before = pins()
    groups = {k: group_result(k, args.work, readers) for k in sorted(GROUPS)}
    totals = {k: Counter() for k in ("first", "second", "overlap")}
    for g in groups.values():
        for k, value in g.items():
            totals[k].update(value)
    if before != pins():
        raise ValueError("Reader changed")
    print(json.dumps(dict(binaries=before, groups=groups, totals=totals), indent=2))


if __name__ == "__main__":
    main()
