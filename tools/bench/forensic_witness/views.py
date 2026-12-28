"""Recreate accepted views in private storage for downstream omission tests."""

import argparse
import gc
import hashlib
import os
from collections import Counter
from pathlib import Path

import context
import measure
import windows

ledger = context.ledger


def collect(study, folder, out):
    receipt = measure.read(
        context.HERE.parents[2] / "review/records/witness/windows" / (study + ".json")
    )
    manifest = measure.read(context.HERE.parent / ("instance_" + study) / "inputs.json")
    if (
        ledger.digest(manifest) != receipt["manifest"]
        or receipt["code"] != windows.trial.sources()
        or receipt["script"] != ledger.reader.sha(Path(windows.__file__))
    ):
        raise ValueError("Versions differ")
    for k, expected in receipt["documents"].items():
        if expected["decisions"]:
            write_views(folder, k, manifest["sources"][k]["sha256"], expected, out)
            gc.collect()


def write_views(folder, k, source, expected, out):
    f = folder / "pdfs" / (k + ".pdf")
    _, h, doc = context.read_one(folder, k)
    rep = measure.read(folder / (k + ".report"))
    if ledger.reader.sha(f) != source or ledger.digest(rep) != expected["first"]:
        raise ValueError("Invalid baseline")
    proposals = list(windows.reconcile(list(windows.windows(doc, rep, h)), Counter()))
    uses = Counter(n for span, _, _ in proposals for n in span)
    raw = hashlib.sha256()
    data = []
    for span, idx, _ in proposals:
        if any(uses[n] != 1 for n in span):
            continue
        raw.update(bytes.fromhex(idx["projection"]))
        data.append(dict(index=idx, pages=[p for p in doc["pages"] if p["number"] in span]))
    if raw.hexdigest() != expected["updated"]:
        raise ValueError("Proposal digest differs")
    path = out / (k + ".json")
    payload = ledger.wire(data)
    if path.exists():
        if path.read_bytes() != payload:
            raise ValueError("Duplicate filing produced different views")
    else:
        with path.open("xb") as f:
            f.write(payload)
    print(k, len(data), flush=True)


if __name__ == "__main__":
    os.umask(0o077)
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("out", type=Path)
    ap.add_argument("--panel", action="append", nargs=2, required=True)
    a = ap.parse_args()
    a.out.mkdir()
    for study, folder in a.panel:
        collect(study, Path(folder), a.out)
