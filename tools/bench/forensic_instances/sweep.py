"""Check an additional candidate against an already scored projection inventory."""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

import leaders
import ledger


def sweep(layouts, pdfs, result):
    old = hashlib.sha256()
    new = hashlib.sha256()
    stats = Counter()
    for name, _, h, doc in ledger.reader.load_data(layouts, pdfs):
        stats["documents"] += 1
        raw = (result / "reports" / (name + ".json")).read_bytes()
        old.update(hashlib.sha256(raw).digest())
        report = json.loads(raw)
        if report["source_blake3"] != doc["source_blake3"] or report["layout_blake3"] != h:
            raise ValueError("Changed native input")
        after = leaders.revise(doc, report, stats)
        if report is not after:
            ledger.build(doc, after, h)
        data = ledger.wire(after)
        stats["changed"] += int(raw != data)
        new.update(hashlib.sha256(data).digest())
    receipt = json.loads((result / "receipt.json").read_bytes())
    if receipt["current"] != old.hexdigest() or stats["documents"] != receipt["stats"]["documents"]:
        raise ValueError("Scope changed")
    return dict(
        stats=stats,
        current=old.hexdigest(),
        extra=new.hexdigest(),
        script=ledger.reader.sha(Path(__file__)),
        leader=ledger.reader.sha(Path(leaders.__file__)),
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    for k in ("layouts", "pdfs", "result"):
        p.add_argument(k, type=Path)
    print(json.dumps(sweep(**vars(p.parse_args())), indent=2, sort_keys=True))
