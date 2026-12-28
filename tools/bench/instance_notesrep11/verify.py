"""Audit note anchors and independent parent and consolidated observations."""

import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3
from prepare import HERE, fingerprint, require


def verify(root):
    registration = json.loads((HERE / "inputs.json").read_bytes())
    truth = json.loads((root / "truth.json").read_bytes())
    require(
        fingerprint(truth) == registration["truth"]
        and truth.keys() == registration["sources"].keys(),
        "Changed keys",
    )
    chosen = json.loads((HERE / "selection.json").read_bytes())
    enrolled = set()
    archives = {"A": "instance_dots9", "B": "instance_dotrep9"}
    for c in chosen:
        source = HERE.parent / archives[c["archive"]] / "acquisition.json"
        [match] = [m for m in json.loads(source.read_bytes()) if m["index"] == c["index"]]
        for scope in ("parent", "consolidated"):
            enrolled.add((match["sha256"], match["url"], c[scope], scope))
    observed = {
        (s["sha256"], s["url"], s["page"], s["scope"]) for s in registration["sources"].values()
    }
    require(len(enrolled) == 2 * len(chosen) == 6 and observed == enrolled, "Selection variance")
    checks = Counter()
    groups = defaultdict(dict)
    for k, s in registration["sources"].items():
        ref = truth[k]
        require(
            ref["source_blake3"] == blake3((root / "pdfs" / (k + ".pdf")).read_bytes()).hexdigest(),
            "Different slice",
        )
        require("issuer" in ref["anchors"][str(s["entity_page"])], "Missing issuer")
        require(
            ("qualifier" in ref["anchors"]["1"]) == (s["scope"] == "parent"),
            "Qualifier",
        )
        info = ref["anchors"]["2"]
        require(
            info["statement"][3] < info["periods"][0][1]
            and info["unit"][3] < ref["label_boxes"][0][1],
            "Crossing anchors",
        )
        for row, label in zip(ref["rows"], ref["label_boxes"], strict=True):
            require(
                len(row["values"]) == len(row["boxes"]) == len(s["years"]) and not row["blank"],
                "Incomplete account",
            )
            for v, b in zip(row["values"], row["boxes"], strict=True):
                require(
                    v is not None and label[2] < b[0] and min(b[3], label[3]) > max(b[1], label[1]),
                    "Misplaced amount",
                )
        require(s["scope"] not in groups[s["sha256"]], "Duplicate")
        groups[s["sha256"]][s["scope"]] = (s["years"], ref["rows"])
        checks.update(slices=1, pages=2, marked_rows=2, amounts=2 * len(s["years"]))
    for pair in groups.values():
        parent = pair["parent"]
        main = pair["consolidated"]
        require(
            parent[0] == main[0] and len(set(parent[0])) == len(parent[0]) in (2, 3),
            "Different periods",
        )
        checks.update(families=1)
        for j, stat in enumerate(("income", "operating")):
            for x, y in zip(parent[1][j]["values"], main[1][j]["values"], strict=True):
                checks[stat + ("_same" if x == y else "_distinct")] += 1
    return checks


if __name__ == "__main__":
    print(json.dumps(verify(Path(sys.argv[1])), sort_keys=True, indent=2))
