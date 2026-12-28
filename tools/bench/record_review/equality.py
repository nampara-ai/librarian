"""Compare private exported table arrays across both joint-test builds."""

import argparse
import hashlib
import json
from pathlib import Path


def read(folder, study):
    files = folder.glob("p*.json") if study == "reserve" else (folder / "records").glob("*.json")
    data = {}
    for file in files:
        report = json.loads(file.read_bytes())
        data[file.name] = (report["source_blake3"], report["tables"])
    return data


def compare(work, study, expected):
    before, after = (read(work / study / arm, study) for arm in ["guarded", "joint"])
    if len(before) != expected or before.keys() != after.keys():
        raise ValueError("Incomplete trial")
    if any(before[k][0] != after[k][0] for k in before):
        raise ValueError("Source alignment failed")
    return {
        "report_sha256": hashlib.sha256((work / study / "report.json").read_bytes()).hexdigest(),
        "pages": expected,
        "different_tables_field": sum(before[k][1] != after[k][1] for k in before),
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    args = parser.parse_args()
    sizes = dict(challenge=160, neighbors=39, periods=54, schedules=60, segmented=54, reserve=35)
    output = {k: compare(args.work, k, n) for k, n in sizes.items()}
    print(json.dumps(output, indent=2, sort_keys=True))
