"""Check the unkeyed cash composition appendix in the exposed confirmation panel."""

import argparse
import json
import re
import subprocess
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pipeline

ledger = pipeline.ledger


def run(root, layouts, indices):
    stats = Counter()
    panels = {}
    for name in ("q2", "q3"):
        doc = json.loads((layouts / (name + ".layout.json")).read_bytes())
        idx = json.loads((indices / (name + ".json")).read_bytes())
        page = doc["pages"][0]
        if doc["source_blake3"] != idx["source_blake3"]:
            raise ValueError("Different source")
        rows = idx["rows"]
        physical = pipeline.cash.custody.Paper(page)
        text = subprocess.check_output(
            ["pdftotext", "-layout", str(root / "pdfs" / (name + ".pdf")), "-"],
            text=True,
            timeout=20,
        )
        lines = ["".join(s.split()) for s in text.splitlines() if s.strip()]
        keys = [
            r
            for r in rows
            if r["label"].casefold().startswith(("cash and cash equivalents", "restricted cash,"))
        ]
        if len(keys) != 4:
            raise ValueError("Missing cash schedule")
        for r in keys:
            try:
                pipeline.lookup(idx, r["label"])
            except ValueError:
                stats["unqualified_refused"] += 1
            else:
                raise ValueError("Repeated row accepted without a selector")
            match = pipeline.lookup(idx, r["label"], row_address=r["address"])["row"]
            words = page["words"]
            raw = r["label"] + "".join(words[i]["text"] for c in r["cells"] for i in c["words"])
            if match != r or len(r["cells"]) != 3 or lines.count("".join(raw.split())) != 1:
                raise ValueError("Printed row discrepancy")
            stats.update(matched_rows=1, matched_amounts=len(r["cells"]))
        for phase, (a, b) in zip(("beginning", "end"), (keys[:2], keys[2:]), strict=True):
            which = physical.which[a["label_words"][0]]
            title = pipeline.cash.p.text(physical.lines[which - 1])
            if not title.casefold().startswith(phase + " of period"):
                raise ValueError("Misplaced phase")
            total = next(
                r
                for r in rows
                if re.search(r"restricted cash at " + phase + " of year$", r["label"], re.I)
            )
            amounts = [pipeline.cash.p.parse(w.t) for w in physical.lines[which + 2]]
            totals = [v[0] for v in amounts if v and v[0] is not None]
            for x, y, c, z in zip(a["cells"], b["cells"], total["cells"], totals, strict=True):
                if not (
                    x["year"] == y["year"] == c["year"]
                    and Decimal(x["value"]) + Decimal(y["value"])
                    == Decimal(c["value"])
                    == Decimal(z)
                ):
                    raise ValueError("Cash mismatch")
                stats["verified_sums"] += 1
        panels[name] = ledger.digest(idx)
    return dict(stats=stats, indices=panels, script=ledger.reader.sha(Path(__file__)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("root", "layouts", "indices"):
        parser.add_argument(key, type=Path)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
