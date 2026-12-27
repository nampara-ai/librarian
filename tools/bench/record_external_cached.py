"""Compare two record projections of the same SEC layouts with a local TableXtract batch."""
import argparse
import json
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path

import record_external as primary
import record_external_peer as peer
from blake3 import blake3


def projection(binary, path, digest, source):
    output = subprocess.run(
        [binary, "records", path, "--expect-layout", digest],
        check=True, capture_output=True, timeout=30,
    )
    doc = json.loads(output.stdout)
    if doc["source_blake3"] != source or doc["layout_blake3"] != digest:
        raise ValueError("Records digest mismatch")
    return doc["tables"]


def overlap(a, b, n):
    return {"both": len(a & b), "first": len(a - b), "second": len(b - a), "neither": n - len(a | b)}


def main():
    primary.LOCK.update({
        "orcl": "41eb3ed51830138bcd76375b88c77ed76b41c0cb57dc9252addeb1a6ea2efd33",
        "transfer": "98cfc36934563c11a6ed29e8bfd1ec2ff9d79df0d455417324b71d5e0f7749db",
    })
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("group", choices=primary.LOCK)
    parser.add_argument("--work", type=Path, default=Path("."))
    parser.add_argument("--peer", type=Path, required=True)
    parser.add_argument("--first", type=Path, required=True)
    parser.add_argument("--second", type=Path, required=True)
    parser.add_argument("--verify-second", type=Path, help="Check exact decoded equality with the second projection")
    args = parser.parse_args()
    peer.verify(args.peer)
    root = args.work / args.group
    truth = primary.checked(root, args.group)
    receipts = [json.loads(s) for s in (root / "raw/librarian-parse.jsonl").read_text().splitlines()]
    if len(receipts) != len(truth) or {r["name"] for r in receipts} != set(truth):
        raise ValueError("Incomplete parse")
    files = [root / "input" / (row["name"] + ".html") for row in receipts]
    batch = peer.batch_peer(args, files, Counter())
    readers = {"first": args.first, "second": args.second}
    scores = {name: Counter() for name in [*readers, "tablextract"]}
    pairs, strict = Counter(), Counter()
    comparisons = {name: Counter() for name in readers}
    for r, file, extracted in zip(receipts, files, batch, strict=True):
        facts = truth[r["name"]]
        stat = r["result"]
        if r["status"] != "parsed" or stat.get("note") or stat.get("already_parsed") or stat["attempts"] != 1:
            raise ValueError("Unclean parse")
        path = root / "raw" / (r["name"] + ".layout.json")
        origin = blake3(file.read_bytes()).hexdigest()
        digest = blake3(path.read_bytes()).hexdigest()
        if stat["layout_blake3"] != digest:
            raise ValueError("Layout mismatch")
        tx, tx_hits = peer.measure(facts, peer.tablextract(extracted))
        scores["tablextract"].update(tx)
        ids, matched = {}, {}
        for name, binary in readers.items():
            tables = projection(binary, path, digest, origin)
            if name == "second" and args.verify_second:
                if projection(args.verify_second, path, digest, origin) != tables:
                    raise ValueError("Second reader returns different records")
            counts, hits = peer.measure(facts, peer.librarian(tables))
            scores[name].update(counts)
            comparisons[name].update(overlap(hits, tx_hits, len(facts)))
            matched[name] = hits
            ids[name] = {i for i, f in enumerate(facts) if primary.compare(tables, [f])["strict"]}
        pairs.update(overlap(matched["first"], matched["second"], len(facts)))
        strict.update(overlap(ids["first"], ids["second"], len(facts)))
    print(json.dumps({
        "group": args.group, "input_key": primary.LOCK[args.group], "peer": peer.PEER,
        "binaries": {key: sha256(path.read_bytes()).hexdigest() for key, path in readers.items()},
        "verified": sha256(args.verify_second.read_bytes()).hexdigest() if args.verify_second else None,
        "physical_overlap": strict, "logical_overlap": pairs,
        "against_peer": comparisons, **scores,
    }, indent=2))


if __name__ == "__main__":
    main()
