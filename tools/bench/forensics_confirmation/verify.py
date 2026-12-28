"""Validate attribution and the new review denominators before opening predictions."""

import json
import sys
from collections import Counter
from pathlib import Path

import pymupdf
from score import LOCK, decisions, gaps, ownership, require, sha


def reference(entry, path):
    tables = []
    addresses = {}
    alerts = []
    pages = []
    with pymupdf.open(path) as doc:
        for p, page in enumerate(doc, 1):
            words = [
                dict(text=s, bbox=dict(x=a, y=b, w=c - a, h=d - b))
                for a, b, c, d, s, *_ in page.get_text("words")
            ]
            pages.append(dict(number=p, words=words))
            name = f"panel-{p}"
            data = entry["pages"][p - 1]
            printed = data["amounts"]
            n = 1 + max(a["pos"][1] for a in printed)
            m = 1 + max(a["pos"][2] for a in printed)
            rows = [
                dict(label=None, values=[None] * m, word_ids=[[] for _ in range(m)])
                for _ in range(n)
            ]
            cols = [None] * m
            for a in printed:
                _, r, c = a["pos"]
                left, top, right, bottom = a["box"]
                ids = [
                    i
                    for i, w in enumerate(words)
                    if w["text"] == a["printed"]
                    and left <= w["bbox"]["x"] < right
                    and top <= w["bbox"]["y"] < bottom
                ]
                require(len(ids) == 1, "Invalid printed slot")
                rows[r]["label"] = a["label"]
                rows[r]["values"][c] = a["decimal"]
                rows[r]["word_ids"][c] = ids
                cols[c] = a["path"]
                addresses[p, r, c] = [name, r, c]
                if p == len(doc) and entry["case"] not in ("basis", "currency"):
                    alerts.append(
                        dict(
                            kind="repeat",
                            cells=[addresses[1, r, c], addresses[p, r, c]],
                            status="conflict" if a["changed"] else "match",
                        )
                    )
            for j in range(1, m):
                alerts.append(
                    dict(
                        kind="arithmetic_sum",
                        cells=[addresses[p, r, j] for r in range(n)],
                        status="conflict" if j in data["broken"] else "match",
                    )
                )
            tables.append(dict(id=name, page=p, columns=cols, rows=rows))
    return dict(pages=pages), dict(tables=tables, checks=alerts)


def check(root):
    payload = (root / "key.json").read_bytes()
    require(sha(payload) == LOCK, "Key changed")
    counts = Counter()
    for name, entry in json.loads(payload).items():
        layout, report = reference(entry, root / "pdfs" / (name + ".pdf"))
        metrics, anchors, exact = ownership(entry, layout, report)
        counts.update(metrics)
        counts.update(gaps(entry, report))
        counts.update(decisions(entry, report, anchors, exact))
        row = report["tables"][0]["rows"][0]
        row["values"][0] = "0"
        require(gaps(entry, report)["omitted_claims"] == 1, "Invented zero accepted")
        damaged, _, _ = ownership(entry, layout, report)
        require(damaged["untraced"] == 1, "Invented figure credited")
        if entry["case"] in ("bridge", "basis", "currency"):
            report["checks"].append(
                dict(kind="repeat", status="conflict", cells=[["panel-1", 1, 1], ["panel-2", 1, 1]])
            )
            added = decisions(entry, report, anchors, exact)
            require(added["repeat_conflict_cross_scope"] == 1, "Cross-scope alarm credited")
        if entry["case"] == "offset":
            wrong = next(event for event in report["checks"] if event["status"] == "conflict")
            wrong["status"] = "match"
            changed = decisions(entry, report, anchors, exact)
            require(
                changed["repeat_match_reversed"] == 1 and changed["repeat_conflict_missed"] == 1,
                "Contradictory match credited",
            )
        if entry["case"] == "changed":
            event = next(
                e
                for e in report["checks"]
                if e["kind"] == "arithmetic_sum" and e["status"] == "conflict"
            )
            event["cells"].pop()
            changed = decisions(entry, report, anchors, exact)
            require(
                changed["arithmetic_conflict_unsupported"] == 1
                and changed["arithmetic_conflict_missed"] == 1,
                "Partial sum credited",
            )
    expected = dict(
        documents=30,
        pages=65,
        targets=1456,
        exact=1456,
        negative_exact=273,
        omitted_slots=130,
        omitted_claims=0,
        repeat_match_exact=428,
        repeat_conflict_exact=20,
        arithmetic_match_exact=198,
        arithmetic_conflict_exact=10,
    )
    for k, v in expected.items():
        require(counts[k] == v, f"Bad denominator {k}")
    print(json.dumps(expected, sort_keys=True))


if __name__ == "__main__":
    check(Path(sys.argv[1]))
