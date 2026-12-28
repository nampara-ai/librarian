"""Compare retained DP-Bench replays against a scored Markdown set.

First --arm is the reference for semantic layout comparison. Each arm takes
a label, its binary and the retained output of a fresh parse. Run in the
same private workspace as the benchmark. Only aggregate data goes to stdout.
"""

import argparse
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

BENCH = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(BENCH), str(BENCH / "comparison")]
import benchmark  # noqa: E402
import dp_pair  # noqa: E402


def read(path):
    return json.loads(path.read_bytes())


def measure(reference, source, binary, expected):
    names = sorted(f.name for f in reference.glob("*.layout.json"))
    md = sorted(source.glob("*.md"))
    if (
        len(names) != 200
        or names != sorted(f.name for f in source.glob("*.layout.json"))
        or [f.stem for f in md] != [f.removesuffix(".layout.json") for f in names]
    ):
        raise ValueError("Incomplete or mismatched input set")
    fingerprint = benchmark.fingerprint(md)
    audit, digest = dp_pair.account(source)
    if audit["failed_documents"]:
        raise ValueError("Word accounting failed")
    counts, delta = Counter(), Counter()
    for name in names:
        a, b = read(reference / name), read(source / name)
        if a.keys() != b.keys() or a["source_blake3"] != b["source_blake3"]:
            raise ValueError("Layout identity mismatch")
        for obj in (a, b):
            del obj["summary"]["timing_ms"]
        counts.update(
            layouts=1,
            changed=int(a != b),
            marked_words=sum(w.get("reread", False) for p in b["pages"] for w in p["words"]),
        )
        delta.update(k for k in a if a[k] != b[k])
    with binary.open("rb") as stream:
        exe_hash = hashlib.file_digest(stream, "sha256").hexdigest()
    return dict(
        executable_sha256=exe_hash,
        counts=counts,
        changed_top_level=delta,
        markdown_sha256=fingerprint,
        layout_sha256=digest,
        accounting=audit,
        markdown_matches_scored_combination=fingerprint == expected,
    )


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("report", type=Path)
    cli.add_argument(
        "--arm", action="append", required=True, nargs=3, metavar=("NAME", "EXE", "OUT")
    )
    args = cli.parse_args()
    expected = read(args.report)["engines"]["after_fast"]["markdown_sha256"]
    reference = Path(args.arm[0][2])
    out = {}
    for label, binary, folder in args.arm:
        if label in out:
            raise ValueError("Duplicate arm")
        out[label] = measure(reference, Path(folder), Path(binary), expected)
    print(json.dumps(out, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
