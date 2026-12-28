"""Run the frozen financial path on one full publisher report in isolation."""

import argparse
import json
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "forensic_instances"))
import ledger  # noqa: E402, I001
import certify  # noqa: E402
import run  # noqa: E402

reader = ledger.reader


def read_one(root, name):
    """Provide the existing reader all its ordinary event and file checks."""
    if not name.isalnum():
        raise ValueError("Unsafe name")
    with tempfile.TemporaryDirectory(dir=root) as temp:
        temp = Path(temp)
        for sub, ext in (("layouts", ".layout.json"), ("pdfs", ".pdf")):
            path = root / sub / (name + ext)
            (temp / path.name).symlink_to(path.resolve(strict=True))
        log = "librarian-parse.jsonl"
        records = [
            line
            for line in (root / "layouts" / log).read_text().splitlines()
            if Path(json.loads(line)["name"]).stem == name
        ]
        (temp / log).write_text("\n".join(records) + "\n")
        [(key, file, h, doc)] = reader.load_data(temp, temp)
        if key != name:
            raise ValueError("Mismatched input")
        return file.resolve(), h, doc


def process(root, name, binary):
    file, h, doc = read_one(root, name)
    before = run.pins(binary)
    native = json.loads(
        subprocess.check_output(
            [binary.resolve(), "records", file, "--expect-layout", h], timeout=150
        )
    )
    if native["source_blake3"] != doc["source_blake3"] or native["layout_blake3"] != h:
        raise ValueError("Wrong native projection")
    stats = Counter()
    reader.verified(doc, reader.declared(native))
    old = run.bridge.combined(doc, native, Counter())
    reader.verified(doc, old)
    chosen = run.election.decide(doc, native, old, stats)
    chosen.update(source_blake3=doc["source_blake3"], layout_blake3=h, mode="experimental")
    reader.verified(doc, chosen)
    checked = certify.adjust(doc, chosen, stats)
    reader.verified(doc, checked)
    revised = ledger.spans.adjust(doc, checked, stats)
    current = ledger.annual_rows.adjust(doc, revised, stats)
    index = ledger.build(doc, current, h)
    if before != run.pins(binary):
        raise ValueError("Inputs changed")
    return dict(
        pages=len(doc["pages"]),
        words=sum(len(p["words"]) for p in doc["pages"]),
        stats=stats,
        limits=len(current["limits"]),
        base=ledger.digest(checked),
        projection=ledger.digest(current),
        index=ledger.digest(index),
        rows=len(index["rows"]),
        inputs=before,
        reader=reader.sha(Path(__file__)),
    ), current


if __name__ == "__main__":
    os.umask(0o077)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("name")
    p.add_argument("binary", type=Path)
    a = p.parse_args()
    receipt, report = process(a.root, a.name, a.binary)
    with (a.root / (a.name + ".report")).open("xb") as f:
        f.write(ledger.wire(report))
    with (a.root / (a.name + ".receipt")).open("xb") as f:
        f.write(ledger.wire(receipt))
    print(a.name, receipt["pages"], receipt["rows"], receipt["limits"])
