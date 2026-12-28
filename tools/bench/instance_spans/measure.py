"""Measure the frozen span audit over independent layouts."""

import argparse
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

from blake3 import blake3

bench = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(bench / "forensic_instances"), str(bench / "forensic_arbiter")]
import spans  # noqa: E402

sys.path.insert(0, str(bench))
from forensics_sign_check.score import audit, polarity, require, sha  # noqa: E402

LOCKS = {
    "9e97a1829de5a33a6bbdb71bd67513668cb00b29fd565483a68c2193c632c016",
    "f1fee0292c1f8ff90a03cb5dc30b0135ab636ba1866f264cc959fa3b4a60657b",
}


def run(layouts, reports, keyfile=None, export=None):
    if export:
        export.mkdir()
    records = (layouts / "librarian-parse.jsonl").read_bytes().splitlines()
    logs = {r["name"]: r for r in map(json.loads, records)}
    require(len(records) == len(logs) > 0, "Duplicate or empty parse receipts")
    require(set(logs) == {p.stem for p in reports.glob("*.json")}, "Missing reports")
    key = None
    if keyfile:
        require(sha(keyfile.read_bytes()) in LOCKS, "Answer key changed")
        key = json.loads(keyfile.read_bytes())
        require(set(key) == set(logs), "Incomplete paired trial")
    counters = Counter()
    before, after = Counter(), Counter()
    digest = hashlib.sha256()
    pages = {}
    for name in sorted(logs):
        raw = (layouts / (name + ".layout.json")).read_bytes()
        source = (reports / (name + ".json")).read_bytes()
        doc = json.loads(raw)
        prior = json.loads(source)
        require(
            doc["source_blake3"] == prior["source_blake3"]
            and prior["layout_blake3"] == blake3(raw).hexdigest(),
            "Wrong inputs",
        )
        updated = spans.adjust(doc, prior, counters)
        spans.bridge.reader.verified(doc, updated)
        body = (json.dumps(updated, sort_keys=True, ensure_ascii=False) + "\n").encode()
        for data in (raw, source, body):
            digest.update(hashlib.sha256(data).digest())
        counters["documents"] += 1
        counters["changed"] += int(updated != prior)
        if export:
            (export / (name + ".json")).write_bytes(body)
        if key:
            truth = key[name]
            audit(truth, raw, updated, logs[name])
            checks = {}
            for label, output, total in (("prior", prior, before), ("updated", updated, after)):
                row = polarity(truth, doc, output)
                total.update(row)
                checks[label] = {
                    k: row[k]
                    for k in (
                        "targets",
                        "emitted",
                        "strict_exact",
                        "wrong_owner",
                        "wrong_polarity",
                        "incomplete",
                    )
                }
            pages[name] = checks
    result = dict(
        stats=counters, artifacts=digest.hexdigest(), reader=sha(Path(spans.__file__).read_bytes())
    )
    if key:
        result.update(key=sha(keyfile.read_bytes()), prior=before, updated=after, pages=pages)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("layouts", type=Path)
    parser.add_argument("reports", type=Path)
    parser.add_argument("--keyfile", type=Path)
    parser.add_argument("--export", type=Path)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
