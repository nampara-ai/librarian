"""Validate ownership, duplicate penalties and participant-level alert measurement."""

import json
import sys
from collections import Counter
from pathlib import Path

import pymupdf
from score import LOCK, REPEAT, ownership, require, score_checks, sha


def build(entry, path):
    pages = []
    tables = []
    addresses = {}
    with pymupdf.open(path) as doc:
        for p, page in enumerate(doc, 1):
            words = [
                dict(text=t, bbox=dict(x=a, y=b, w=c - a, h=d - b))
                for a, b, c, d, t, *_ in page.get_text("words")
            ]
            pages.append(dict(number=p, words=words))
            name = f"table-{p}"
            printed = entry["pages"][p - 1]["amounts"]
            rows = []
            for start in range(0, len(printed), 4):
                chunk = printed[start : start + 4]
                indices = []
                for j, f in enumerate(chunk):
                    lft, top, right, btm = f["box"]
                    ids = [
                        i
                        for i, w in enumerate(words)
                        if w["text"] == f["printed"]
                        and lft <= w["bbox"]["x"] < right
                        and top <= w["bbox"]["y"] < btm
                    ]
                    require(len(ids) == 1, "Unexpected source")
                    indices.append(ids)
                    addresses[tuple(f["pos"])] = [name, len(rows), j]
                rows.append(
                    dict(
                        label=chunk[0]["label"],
                        values=[f["decimal"] for f in chunk],
                        word_ids=indices,
                    )
                )
            tables.append(
                dict(id=name, page=p, columns=[f["path"] for f in printed[:4]], rows=rows)
            )
    checks = []
    for p, source in enumerate(entry["pages"], 1):
        if entry["case"] == "continued" and p == 2:
            break
        for col in range(4):
            members = [
                addresses[(2 if entry["case"] == "continued" and r >= 3 else p, r, col)]
                for r in range(6)
            ]
            checks.append(
                dict(
                    kind="arithmetic_sum",
                    cells=members,
                    status="conflict" if col in source["failures"] else "match",
                )
            )
    if entry["case"] in REPEAT:
        for fact in entry["pages"][1]["amounts"]:
            _, r, c = fact["pos"]
            checks.append(
                dict(
                    kind="repeat",
                    cells=[addresses[1, r, c], addresses[2, r, c]],
                    status="conflict" if fact["revised"] else "match",
                )
            )
    return dict(pages=pages), dict(tables=tables, checks=checks)


def run(root):
    data = (root / "key.json").read_bytes()
    require(sha(data) == LOCK, "Unrecognized trial")
    aggregate = Counter()
    for stem, entry in json.loads(data).items():
        layout, report = build(entry, root / "pdfs" / (stem + ".pdf"))
        counts, facts, exact = ownership(entry, layout, report)
        aggregate.update(counts)
        aggregate.update(score_checks(entry, report, facts, exact))
        if entry["case"] == "offset":
            event = next(e for e in report["checks"] if e["status"] == "conflict")
            event["status"] = "match"
            altered = score_checks(entry, report, facts, exact)
            require(
                altered["repeat_match_reversed"] == 1 and altered["repeat_conflict_missed"] == 1,
                "Lost reversal",
            )
            event["cells"][0] = event["cells"][1]
            altered = score_checks(entry, report, facts, exact)
            require(altered["repeat_match_unsupported"] == 1, "Reused address credited")
        if entry["case"] == "single":
            table = report["tables"][0]
            row = table["rows"][0]
            table["columns"].reverse()
            changed, _, _ = ownership(entry, layout, report)
            require(changed["wrong_owner"] == 24, "Mirrored periods accepted")
            table["columns"].reverse()
            table["rows"].append(row)
            changed, _, _ = ownership(entry, layout, report)
            require(
                changed["multiple"] == 4
                and changed["duplicate_extra"] == 4
                and changed["exact"] == 20
                and changed["emitted"] == 28,
                "Duplicate accepted",
            )
            table["rows"].pop()
            row["word_ids"][2] = []
            row["values"][3] = "0"
            changed, _, _ = ownership(entry, layout, report)
            require(
                changed["untraced"] == 1
                and changed["missing"] == 1
                and changed["wrong_amount"] == 1
                and changed["exact"] == 22,
                "Bad links accepted",
            )
    expected = dict(
        documents=60,
        pages=108,
        targets=2448,
        exact=2448,
        negative_exact=408,
        repeat_match_exact=558,
        repeat_conflict_exact=18,
        arithmetic_match_exact=396,
        arithmetic_conflict_exact=12,
    )
    for key, count in expected.items():
        require(aggregate[key] == count, f"Invalid expected count {key}")
    print(json.dumps(expected, sort_keys=True))


if __name__ == "__main__":
    run(Path(sys.argv[1]))
