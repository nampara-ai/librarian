"""Paired, single-process-at-a-time CLI replay on saved Linux whole-document layouts."""

import argparse
import json
import resource
import subprocess
import time
from hashlib import sha256
from pathlib import Path
from statistics import median

from blake3 import blake3


def check(folders):
    items = []
    sources = set()
    for folder in folders:
        for line in (folder / "librarian-parse.jsonl").read_text().splitlines():
            event = json.loads(line)
            name = event["name"]
            entry = event["result"]
            if (event["status"] != "parsed" or Path(name).name != name or entry["attempts"] != 1
                    or entry.get("note") or entry.get("already_parsed") or entry["source_blake3"] in sources):
                raise ValueError("Unclean or duplicated source")
            path = folder / (name + ".layout.json")
            contents = path.read_bytes()
            if (blake3(contents).hexdigest() != entry["layout_blake3"]
                    or json.loads(contents)["source_blake3"] != entry["source_blake3"]):
                raise ValueError("Digest mismatch")
            sources.add(entry["source_blake3"])
            items.append((path, entry["layout_blake3"]))
    if not items:
        raise ValueError("Empty workload")
    return sorted(items, key=lambda x: x[1])


def cpu():
    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime


def run(binary, items):
    start = time.perf_counter()
    first = cpu()
    for path, digest in items:
        subprocess.run([binary, "records", path, "--expect-layout", digest],
                       stdout=subprocess.DEVNULL, check=True, timeout=30)
    return dict(cpu=cpu() - first, wall=time.perf_counter() - start)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("first", type=Path)
    cli.add_argument("second", type=Path)
    cli.add_argument("folders", nargs="+", type=Path)
    args = cli.parse_args()
    items = check(args.folders)
    pins = {}
    trials = {"first": [], "second": []}
    binaries = {"first": args.first, "second": args.second}
    for tag, binary in binaries.items():
        pins[tag] = sha256(binary.read_bytes()).hexdigest()
        run(binary, items)
    for i in range(4):
        for tag in reversed(binaries) if i % 2 else binaries:
            trials[tag].append(run(binaries[tag], items))
    for tag, binary in binaries.items():
        if pins[tag] != sha256(binary.read_bytes()).hexdigest():
            raise ValueError("Binary changed")
    medians = {k: {metric: median(t[metric] for t in v) for metric in ("cpu", "wall")}
               for k, v in trials.items()}
    print(json.dumps(dict(pins=pins, layouts=len(items), medians=medians, trials=trials), indent=2))


if __name__ == "__main__":
    main()
