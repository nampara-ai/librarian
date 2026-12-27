"""Compare two records readers on the same receipt-checked SEC layouts.

Shares the physical, logical and numeric definitions with the original scorers.
Reports paired changes in eligible fields and summaries by whole issuer. No
reference text, predicted values or individual document results are published.
"""

import argparse
import json
import random
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_peer as peer
from blake3 import blake3
from record_external_cached import overlap, projection

SEED = 20261227


def physical(tables, facts):
    """Recover the ID sets for paired counts. Verify against the original total per table."""
    counts = primary.compare(tables, facts)
    rows = primary.index(tables[0]) if len(tables) == 1 else []
    strict, figures = set(), set()
    for i, f in enumerate(facts):
        if f["row"] >= len(rows):
            continue
        row = rows[f["row"]]
        value, path = row["fields"].get(f["slot"], (None, []))
        if row["label"] != f["label"] or value != Decimal(f["signed"]) or path != f["path"]:
            continue
        if [y for t in path for y in primary.YEAR.findall(t)] != [f["date"][:4]]:
            continue
        if f["section"] and row["section"] != f["section"]:
            continue
        strict.add(i)
        if primary.diagnostic(row, f["slot"], value, True).get("figures_strict"):
            figures.add(i)
    if len(strict) != counts["strict"] or len(figures) != counts["figures_strict"]:
        raise ValueError("Disagreement with the reference scorer")
    for t in tables:
        checks = t.get("checks", [])
        counts.update(
            {
                "checks": len(checks),
                "residuals": sum(any(int(n) for n in c["residuals"]) for c in checks),
                "swap_hints": sum(bool(c.get("possible_swap")) for c in checks),
                "unchecked_tables": int("total_unchecked" in t["review"]),
            }
        )
    return counts, strict, figures


def issuer_delta(totals, metric):
    """Descriptive range for pooled percentage point change, resampling whole issuers."""
    blocks = [(totals[k][metric], totals[k]["eligible"]) for k in sorted(totals)]
    result = {
        "higher": sum(d > 0 for d, _ in blocks),
        "equal": sum(d == 0 for d, _ in blocks),
        "lower": sum(d < 0 for d, _ in blocks),
        "mean_issuer_pp": 100 * sum(d / n for d, n in blocks) / len(blocks),
        "pooled_pp": 100 * sum(d for d, _ in blocks) / sum(n for _, n in blocks),
    }
    if len(blocks) > 1:
        draws = []
        rng = random.Random(SEED)  # noqa: S311 - reproducible issuer bootstrap
        for _ in range(10_000):
            sample = rng.choices(blocks, k=len(blocks))
            draws.append(100 * sum(d for d, _ in sample) / sum(n for _, n in sample))
        draws.sort()
        result["issuer_resample_95_pp"] = [draws[249], draws[9749]]
    return result


def compare(args):
    peer.verify(args.peer)
    readers = {"first": args.first, "second": args.second}
    binaries = {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}
    root = args.work / args.group
    truth = primary.checked(root, args.group)
    receipts = [
        json.loads(s) for s in (root / "raw/librarian-parse.jsonl").read_text().splitlines()
    ]
    if not truth or len(receipts) != len(truth) or {r["name"] for r in receipts} != set(truth):
        raise ValueError("Incomplete parse")
    files = [root / "input" / (r["name"] + ".html") for r in receipts]
    batch = peer.batch_peer(args, files, Counter())
    stats = defaultdict(Counter)
    against = {name: Counter() for name in readers}
    issuers = defaultdict(Counter)
    for r, file, extracted in zip(receipts, files, batch, strict=True):
        facts = truth[r["name"]]
        issuer = issuers[r["name"].rstrip("0123456789")]
        issuer["eligible"] += len(facts)
        sr = r["result"]
        if (
            r["status"] != "parsed"
            or sr.get("note")
            or sr.get("already_parsed")
            or sr["attempts"] != 1
        ):
            raise ValueError("Unclean parse")
        path = root / "raw" / (r["name"] + ".layout.json")
        source, digest = (
            blake3(file.read_bytes()).hexdigest(),
            blake3(path.read_bytes()).hexdigest(),
        )
        if sr["source_blake3"] != source or sr["layout_blake3"] != digest:
            raise ValueError("Parse receipt mismatch")
        counts, tx = peer.measure(facts, peer.tablextract(extracted))
        stats["tablextract"].update(counts)
        fields = defaultdict(dict)
        for name, binary in readers.items():
            tables = projection(binary, path, digest, source)
            counts, strict, figures = physical(tables, facts)
            stats[name + "_physical"].update(counts)
            logical, matched = peer.measure(facts, peer.librarian(tables))
            stats[name].update(logical)
            against[name].update(overlap(matched, tx, len(facts)))
            fields["logical"][name] = matched
            fields["physical"][name] = strict
            fields["figures"][name] = figures
        for metric, hits in fields.items():
            pair = overlap(hits["first"], hits["second"], len(facts))
            issuer[metric] += pair["second"] - pair["first"]
            stats[metric + "_overlap"].update(pair)
        issuer["logical_vs_peer"] += len(fields["logical"]["second"]) - len(tx)
    if binaries != {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}:
        raise ValueError("Executable changed during scoring")
    return {
        "group": args.group,
        "input_key": primary.LOCK[args.group],
        "peer": peer.PEER,
        "binaries": binaries,
        "against_peer": against,
        **stats,
        "issuers": len(issuers),
        "seed": SEED,
        "issuer_change": {m: issuer_delta(issuers, m) for m in [*fields, "logical_vs_peer"]},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("group", choices=primary.LOCK)
    parser.add_argument("--work", type=Path, default=Path("."))
    parser.add_argument("--peer", type=Path, required=True)
    parser.add_argument("--first", type=Path, required=True)
    parser.add_argument("--second", type=Path, required=True)
    print(json.dumps(compare(parser.parse_args()), indent=2))


if __name__ == "__main__":
    main()
