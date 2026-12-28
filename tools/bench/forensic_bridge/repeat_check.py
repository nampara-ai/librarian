"""Compare two native layout runs and all of their downstream claims."""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

from blake3 import blake3


def check(layouts, run):
    report = json.loads(run.with_suffix(".json").read_bytes())
    paths = sorted(layouts.glob("*.layout.json"))
    digest = hashlib.sha256()
    projections = {k: hashlib.sha256() for k in report["output_sets"]}
    inventory = {}
    if not paths:
        raise ValueError("Empty layout set")
    for file in paths:
        name = file.name.removesuffix(".layout.json")
        data = file.read_bytes()
        h = blake3(data).hexdigest()
        digest.update(bytes.fromhex(h))
        layout = json.loads(data)
        timing = layout["summary"].pop("timing_ms", None)
        claims = {}
        for k, checksum in projections.items():
            raw = (run / k / (name + ".json")).read_bytes()
            checksum.update(hashlib.sha256(raw).digest())
            c = json.loads(raw)
            if c.pop("layout_blake3") != h or c["source_blake3"] != layout["source_blake3"]:
                raise ValueError("Unbound projection")
            claims[k] = c
        inventory[name] = (layout, timing, claims)
    if report["layout_set"] != digest.hexdigest() or report["output_sets"] != {
        k: v.hexdigest() for k, v in projections.items()
    }:
        raise ValueError("Inventory digest mismatch")
    return inventory, report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for n in ("layouts_a", "base", "layouts_b", "repeat"):
        p.add_argument(n, type=Path)
    a = p.parse_args()
    left, base = check(a.layouts_a, a.base)
    right, repeat = check(a.layouts_b, a.repeat)
    if left.keys() != right.keys() or base["inputs"] != repeat["inputs"]:
        raise ValueError("Sources or executables changed")
    diff = Counter()
    for k in left:
        l1, t1, c1 = left[k]
        l2, t2, c2 = right[k]
        diff.update(
            timing_changed=int(t1 != t2),
            layout_content_changed=int(l1 != l2),
            projection_changed=int(c1 != c2),
        )
    print(
        json.dumps(
            dict(
                documents=len(left),
                differences=diff,
                original=base["layout_set"],
                repeated=repeat["layout_set"],
                binaries=json.loads((a.repeat.parent / "complete.json").read_bytes()),
            ),
            indent=2,
            sort_keys=True,
        )
    )
    if diff["layout_content_changed"] or diff["projection_changed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
