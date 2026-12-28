"""Supplementary, post-protocol check after a physical span mismatch.

Retain record_pressure.py unchanged. Collapse columns in which no input cell
ever starts, provided the row identities and every printed cell survive. Score
the unchanged cases and compacted cases separately with the original scorer.
The conservative bound gives no credit to any amount in a compacted table.
"""

import argparse
import json
from pathlib import Path
from tempfile import TemporaryDirectory

import record_pressure as initial


def compact(cells):
    starts = sorted({j for _, j in cells})
    return {
        (i, starts.index(j)): (s, sum(j <= k < j + n for k in starts))
        for (i, j), (s, n) in cells.items()
    }


def partition(folder, cases, binaries, events):
    with TemporaryDirectory() as td:
        work = Path(td) / folder.name
        raw = work / "raw"
        raw.mkdir(parents=True)
        lines = []
        for e in events:
            if e["name"] in cases:
                lines.append(json.dumps(e))
                p = raw / (e["name"] + ".layout.json")
                p.write_bytes((folder / "raw" / p.name).read_bytes())
        (raw / "librarian-parse.jsonl").write_text("\n".join(lines))
        return initial.evaluate(work, cases, binaries, False)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("folder", type=Path, help="Folder containing the original reserved layouts")
    p.add_argument("--before", type=Path, required=True)
    p.add_argument("--after", type=Path, required=True)
    args = p.parse_args()
    work = args.folder.resolve() / "reserved"
    if initial.fingerprint("reserved") != initial.LOCK["reserved"]:
        raise ValueError("Source case digest mismatch")
    groups = {"unchanged": {}, "compacted": {}}
    cases = initial.samples("reserved")
    for key, (line, source, kinds, grid) in cases.items():
        converted = compact(grid)
        label = "unchanged" if converted == grid else "compacted"
        groups[label][key] = (line, source, kinds, converted)
    log = (work / "raw/librarian-parse.jsonl").read_text().splitlines()
    events = [json.loads(line) for line in log]
    if len(events) != len(cases) or {e["name"] for e in events} != set(cases):
        raise ValueError("Missing source table")
    bins = {"before": args.before.resolve(), "after": args.after.resolve()}
    results = {k: partition(work, v, bins, events) for k, v in groups.items()}
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
