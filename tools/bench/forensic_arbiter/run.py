"""Evaluate records, financial geometry and arbitration on one native extraction."""

import argparse
import hashlib
import json
import os
import subprocess
import time
from collections import Counter
from pathlib import Path

import continuity
import election
import evidence
import folio
import fragments
import mirror
import recheck
import ruled
import safety
import strips

bridge = evidence.bridge
reader = bridge.reader


def pins(binary):
    modules = (
        bridge,
        reader,
        bridge.physical,
        bridge.rulings,
        reader.arithmetic,
        bridge.geometry,
        bridge.hierarchy,
        bridge.annual,
        bridge.defense,
        bridge.periods,
        election,
        safety,
        recheck,
        folio,
        strips,
        ruled,
        continuity,
        fragments,
        mirror,
        evidence,
    )
    files = [Path(m.__file__) for m in modules] + [Path(__file__)]
    return dict(records=reader.sha(binary), **{p.name: reader.sha(p) for p in files})


def main(layouts, pdfs, out, binary):
    lock = pins(binary)
    out.mkdir()
    arms = ("native", "finance", "decision")
    digests = {a: hashlib.sha256() for a in arms}
    layout_digest = hashlib.sha256()
    totals = {a: Counter() for a in arms}
    for arm in arms:
        (out / arm).mkdir()
    stats = Counter()
    cost = Counter()
    started = time.perf_counter()
    for name, file, h, doc in reader.load_data(layouts, pdfs):
        layout_digest.update(bytes.fromhex(h))
        ts = time.perf_counter()
        native = json.loads(
            subprocess.check_output(
                [binary.resolve(), "records", file, "--expect-layout", h], timeout=60
            )
        )
        if native["source_blake3"] != doc["source_blake3"] or native["layout_blake3"] != h:
            raise ValueError("Source mismatch")
        first = reader.declared(native)
        cost["native"] += time.perf_counter() - ts
        ts = time.perf_counter()
        previous = bridge.combined(doc, native, Counter())
        cost["finance"] += time.perf_counter() - ts
        ts = time.perf_counter()
        chosen = election.decide(doc, native, previous, stats)
        cost["arbitration"] += time.perf_counter() - ts
        for arm, report in zip(arms, (first, previous, chosen), strict=True):
            result = dict(
                report,
                source_blake3=doc["source_blake3"],
                layout_blake3=h,
                mode="declared" if arm == "native" else "experimental",
            )
            words = reader.verified(doc, result)
            totals[arm].update(
                documents=1,
                pages=len(doc["pages"]),
                words=words,
                limits=len(result["limits"]),
                tables=len(result["tables"]),
                figures=sum(len(bridge.claims(t)) for t in result["tables"]),
                withheld=len(result.get("withheld", [])),
            )
            totals[arm].update(c["kind"] + "_" + c["status"] for c in result["checks"])
            data = (json.dumps(result, ensure_ascii=False, sort_keys=True) + "\n").encode()
            (out / arm / (name + ".json")).write_bytes(data)
            digests[arm].update(hashlib.sha256(data).digest())
        stats["changed_documents"] += int(chosen is not previous)
    cost["total"] = time.perf_counter() - started
    if lock != pins(binary):
        raise ValueError("Implementation changed")
    return dict(
        inputs=lock,
        layout_set=layout_digest.hexdigest(),
        outputs={k: v.hexdigest() for k, v in digests.items()},
        stats=stats,
        totals=totals,
        seconds=cost,
    )


if __name__ == "__main__":
    os.umask(0o077)
    ap = argparse.ArgumentParser(description=__doc__)
    for s in ["layouts", "pdfs", "out", "binary"]:
        ap.add_argument(s, type=Path)
    a = ap.parse_args()
    print(json.dumps(main(a.layouts, a.pdfs, a.out, a.binary), sort_keys=True, indent=2))
