"""Post-extraction coordinate and indexing perturbations of an existing run.

Native membership stays fixed. No transformed document is serialized as
a source receipt. These checks do not exercise actual re-rendering.
"""

import argparse
import copy
import json
import subprocess
from collections import Counter
from pathlib import Path

import bridge
from retention import signature


def transformed(doc, native, scale, offset, reverse):
    fixture = copy.deepcopy(dict(pages=doc["pages"]))
    records = copy.deepcopy(native)
    sizes = {}
    for page in fixture["pages"]:
        sizes[page["number"]] = len(page["words"])
        if reverse:
            page["words"].reverse()
        for word in page["words"]:
            if word.get("size"):
                word["size"] *= scale
        for b in [w["bbox"] for w in page["words"]] + page["rules"]:
            for k in ("x", "y", "w", "h"):
                b[k] = b[k] * scale + (offset if k in ("x", "y") else 0)
    if reverse:
        for t in records["tables"]:
            end = sizes[t["page"]] - 1
            for r in t["records"]:
                for c in r["cells"]:
                    if "words" in c:
                        c["words"] = [end - i for i in c["words"]]
    result = bridge.combined(fixture, records, Counter())
    bridge.reader.verified(fixture, result)
    if reverse:
        for table in result["tables"]:
            end = sizes[table["page"]] - 1
            for row in table["rows"]:
                row["word_ids"] = [[end - i for i in ids] for ids in row["word_ids"]]
    return signature(result)


def measure(layouts, pdfs, binary):
    totals = {}
    for _, file, h, doc in bridge.reader.load_data(layouts, pdfs):
        data = json.loads(
            subprocess.check_output(
                [binary.resolve(), "records", file, "--expect-layout", h], timeout=60
            )
        )
        if data["source_blake3"] != doc["source_blake3"] or data["layout_blake3"] != h:
            raise ValueError("Mismatched source")
        prior, oldscope = signature(bridge.combined(doc, data, Counter()))
        for name, scale, offset, reverse in [
            ("narrow", 0.71, 20, False),
            ("wide", 1.63, 73, False),
            ("reindex", 1, 0, True),
            ("mixed", 1.17, 49, True),
        ]:
            current, scope = transformed(doc, data, scale, offset, reverse)
            totals.setdefault(name, Counter()).update(
                documents=1,
                prior=prior.total(),
                current=current.total(),
                changed_documents=int(oldscope != scope),
                lost=(prior - current).total(),
                added=(current - prior).total(),
                scope_lost=(oldscope - scope).total(),
            )
    return totals


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    for arg in ("layouts", "pdfs", "binary"):
        ap.add_argument(arg, type=Path)
    a = ap.parse_args()
    print(json.dumps(measure(a.layouts, a.pdfs, a.binary), sort_keys=True, indent=2))
