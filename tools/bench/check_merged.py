"""Check all frozen merged-header cases with both native and proposed layouts."""
import argparse
import json
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path

from table_student import norm


def cells(anchors):
    return sorted((c["row"], c["col"], c.get("rowspan", 1), c.get("colspan", 1),
                   norm(c["text"]), c.get("header", False)) for c in anchors)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ["reader", "pdfium", "cases"]:
        p.add_argument(arg, type=Path)
    args = p.parse_args()
    plan = Path(__file__).resolve().parents[2] / "review/teacher-trial/merged-manifest.json"
    data = json.loads(plan.read_text())
    truth = {}
    for row in data["cases"]:
        key = row["id"]
        for ext, digest in row["sha256"].items():
            if sha256((args.cases / f"{key}.{ext}").read_bytes()).hexdigest() != digest:
                raise ValueError("changed frozen inputs")
        truth[key] = cells(json.loads((args.cases / f"{key}.json").read_text())["cells"])
    results = subprocess.check_output([args.reader, args.pdfium, args.cases,
                                       *sorted(args.cases.glob("*.pdf"))])
    scores = Counter()
    for line in results.splitlines():
        result = json.loads(line)
        correct = truth.pop(result["id"])
        scores["pages"] += 1
        scores["spans"] += sum(c[3] > 1 for c in correct)
        used = result["teacher"] is not None
        scores["accepted"] += used
        for kind, elements in (("native", result["fast"]),
                               ("final", result["teacher"] if used else result["fast"])):
            tables = [e for e in elements if e.get("cells")]
            actual = cells(tables[0]["cells"]) if len(tables) == 1 else []
            scores[kind + "_exact_including_header_roles"] += actual == correct
            exact = [c[:-1] for c in actual] == [c[:-1] for c in correct]
            scores[kind + "_exact_anchors_text_and_spans"] += exact
            if kind == "final":
                scores["incorrect_adoptions"] += used and not exact
    if truth or scores["pages"] != 24:
        raise ValueError("incomplete run")
    print(json.dumps(scores, indent=2))


if __name__ == "__main__":
    main()
