"""Aggregate diagnoses for logical-key disagreements on a locked receipt set."""

import argparse
import json
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_archive as archive
import record_external_fresh as fresh
import record_external_peer as peer
import record_external_retro as retro
import record_external_scale as scale
from record_external_blind import verified
from record_external_cached import projection

GROUPS = {g: module for module in [fresh, scale, retro, archive] for g in module.GROUPS}


def inspect_fields(tables, facts):
    counts, _ = peer.measure(facts, peer.librarian(tables))
    checks = Counter(eligible=len(facts), different_value=0)
    labels = {f["label"] for f in facts if f["section"]}
    positions = {(f["row"], f["slot"]) for f in facts}

    def identity(label, section, path):
        return (label, section.rstrip(":") if label in labels else "", tuple(path))

    rows = primary.index(tables[0]) if len(tables) == 1 else []
    keys = [identity(f["label"], f["section"], f["path"]) for f in facts]
    multiplicity = Counter(keys)
    output = defaultdict(list)
    for i, row in enumerate(rows):
        for slot, (value, path) in row["fields"].items():
            output[identity(row["label"], row["section"], path)].append((i, slot, value))
    for key, fact in zip(keys, facts, strict=True):
        if multiplicity[key] != 1 or len(output[key]) != 1:
            continue
        i, slot, value = output[key][0]
        if value == Decimal(fact["signed"]):
            continue
        checks["different_value"] += 1
        checks["predicted_on_other_row"] += i != fact["row"]
        checks["predicted_at_eligible_position"] += (i, slot) in positions
        checks["required_section"] += bool(fact["section"])
        checks["predicted_at_inferred_section_table"] += "inferred_section" in tables[0]["review"]
        checks["predicted_at_repeated_displayed_section"] += (
            bool(key[1])
            and sum(len(r["cells"]) == 1 and r["label"].rstrip(":") == key[1] for r in rows) >= 2
        )
        if fact["row"] >= len(rows):
            continue
        original = rows[fact["row"]]
        if fact["slot"] >= len(original["cells"]):
            continue
        checks["same_physical_column"] += (
            rows[i]["cells"][slot]["col"] == original["cells"][fact["slot"]]["col"]
        )
        own, path = original["fields"].get(fact["slot"], (None, []))
        checks["physical_amount_label_path_intact"] += (
            own == Decimal(fact["signed"]) and key[0] == original["label"] and tuple(path) == key[2]
        )
        checks["missing_required_source_section"] += bool(key[1]) and not original["section"]
    if counts["different_value"] != checks["different_value"]:
        raise ValueError("Disagreement count differs from the logical-key scorer")
    return checks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("group", choices=GROUPS)
    parser.add_argument("--work", type=Path, default=Path("."))
    parser.add_argument("--reader", type=Path, required=True)
    args = parser.parse_args()
    GROUPS[args.group].register()
    root = args.work / args.group
    facts = primary.checked(root, args.group)
    names = sorted(facts)
    receipts = verified(root, names)
    pin = sha256(args.reader.read_bytes()).hexdigest()
    result = Counter()
    for name, (_, layout, digest, source) in zip(names, receipts, strict=True):
        tables = projection(args.reader, layout, digest, source)
        result.update(inspect_fields(tables, facts[name]))
    if pin != sha256(args.reader.read_bytes()).hexdigest():
        raise ValueError("Reader changed")
    print(
        json.dumps(
            {
                "group": args.group,
                "input": primary.LOCK[args.group],
                "reader": pin,
                "counters": result,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
