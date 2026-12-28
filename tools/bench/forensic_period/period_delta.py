"""Post-opening paired diagnostic. Use with frozen regional BEA keys and reports."""

import argparse
import json
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import score
from forensic_external.score import label, locate
from period import MANIFEST, check, digest, fold, sha


def physically_claimed(doc, page, report):
    words = [
        (
            w["bbox"]["x"] + w["bbox"]["w"] / 2,
            w["bbox"]["y"] + w["bbox"]["h"] / 2,
            w["text"].strip(),
        )
        for w in page["words"]
    ]
    boxes = {}
    for (stub, vals), cells in zip(doc["rows"], doc["boxes"], strict=True):
        for idx, (v, cell) in enumerate(zip(vals, cells, strict=True)):
            if v is not None:
                boxes[label(stub), idx] = cell
    _, by_digits = locate(words, boxes)
    paths = Counter()
    for table in report["tables"]:
        for row in table["rows"]:
            for v, ids, path in zip(
                row["values"], row["word_ids"], table["columns"], strict=True
            ):
                if v is None:
                    continue
                digits = frozenset(
                    i for i in ids if any(c.isdecimal() for c in words[i][2])
                )
                stub, idx = by_digits[digits]
                check(stub == label(row["label"]), "Unexpected stub difference")
                head = " ".join(path)
                if fold(head) != fold(doc["columns"][idx]):
                    paths[idx + 1, head] += 1
    return [
        {"column": c, "expected": doc["columns"][c - 1], "emitted": h, "count": n}
        for (c, h), n in sorted(paths.items())
    ]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for part in ("root", "layouts", "peer", "bridge"):
        p.add_argument(part, type=Path)
    a = p.parse_args()
    key = json.loads((a.root / "truth.json").read_bytes())
    check(digest(key) == json.loads(MANIFEST.read_bytes())["answers"], "Changed key")
    arms, states = {}, {}
    pages = defaultdict(dict)
    for name in ("peer", "bridge"):
        reports = getattr(a, name)
        summary, states[name] = score.evaluate(a.root, key, a.layouts, reports)
        arms[name] = summary["artifacts_sha256"]
        for stem, doc in sorted(key.items()):
            report = json.loads((reports / (stem + ".json")).read_bytes())
            page = json.loads((a.layouts / (stem + ".layout.json")).read_bytes())[
                "pages"
            ][0]
            tally, _ = score.measure(doc, report, page)
            check(
                tally["strict_exact"] == tally["exact"], "Exact does not imply strict"
            )
            check(tally["physical_exact"] == tally["emitted"], "Check physical claims")
            paths = physically_claimed(doc, page, report)
            check(
                sum(r["count"] for r in paths) == tally["physical_wrong_heading"],
                "Paths",
            )
            pages[stem][name] = {
                "exact": tally["exact"],
                "physical_omitted": tally["physical_omitted"],
                "outside": tally["outside"],
                "multiple": tally["multiple"],
                "wrong_headings": paths,
                "withheld_review": [t["review"] for t in report.get("withheld", [])],
            }
    pairs = defaultdict(Counter)
    rows = []
    for stem, doc in sorted(key.items()):
        pages[stem]["family"] = doc["family"]
        local = Counter()
        for stub, vals in doc["rows"]:
            for col, v in zip(doc["columns"], vals, strict=True):
                if v is None:
                    continue
                k = stem, label(stub), fold(col)
                left, right = (states[n][k] for n in ("peer", "bridge"))
                group = {
                    (True, True): "both",
                    (True, False): "peer_only",
                    (False, True): "bridge_only",
                    (False, False): "neither",
                }[left == "exact", right == "exact"]
                local[group] += 1
                pairs["transitions"][f"{left}_to_{right}"] += 1
                if Decimal(v.replace(",", "")) < 0:
                    pairs["negative"][group] += 1
                rows.append([*k, left, right])
        pages[stem]["intersection"] = local
        pairs["all"].update(local)
        pairs[doc["family"]].update(local)
    ids = {tuple(r[:3]) for r in rows}
    check(
        len(rows) == len(ids) and all(ids == s.keys() for s in states.values()),
        "Inventory",
    )
    print(
        json.dumps(
            {
                "truth_sha256": digest(key),
                "scorer_sha256": sha(Path(score.__file__).read_bytes()),
                "artifacts_sha256": arms,
                "target_pairs_sha256": digest(sorted(rows)),
                "strict_intersection": pairs,
                "pages": pages,
            },
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
