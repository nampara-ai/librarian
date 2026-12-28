"""Validate all signed targets and deliberately corrupt signs, labels and supports."""

import json
import sys
from collections import Counter
from pathlib import Path

from score import measure
from transactions import MANIFEST, check, digest


def ideal(doc):
    words = []
    rows = []
    for (name, vals), boxes in zip(doc["rows"], doc["boxes"], strict=True):
        references = []
        for v, box in zip(vals, boxes, strict=True):
            if v is None:
                references.append([])
                continue
            x, y, r, b = box
            references.append([len(words)])
            words.append(dict(text=v, bbox=dict(x=x, y=y, w=r - x, h=b - y)))
        rows.append(
            dict(
                label=name,
                prefix=str(doc["first_line"] + len(rows)),
                values=[v.replace(",", "") if v else None for v in vals],
                word_ids=references,
            )
        )
    return dict(
        tables=[dict(id="oracle", page=1, columns=[[c] for c in doc["columns"]], rows=rows)]
    ), dict(words=words)


def main():
    key = json.loads((Path(sys.argv[1]) / "truth.json").read_text())
    check(digest(key) == json.loads(MANIFEST.read_text())["answers"], "Source key mismatch")
    total = Counter()
    for doc in key.values():
        report, page = ideal(doc)
        stats, _ = measure(doc, report, page)
        check(
            stats["strict_exact"] == stats["exact"] == stats["targets"] == stats["emitted"],
            "Oracle mismatch",
        )
        total.update(stats)
    check(
        (total["targets"], total["negative"], total["zero"], total["missing_slots"])
        == (1478, 348, 0, 70),
        "Reference changed",
    )
    doc = next(v for v in key.values() if v["family"] == "investment")
    report, page = ideal(doc)
    table = report["tables"][0]
    row, i = next(
        (r, i) for r in table["rows"] for i, s in enumerate(r["values"]) if s and s.startswith("-")
    )
    row["values"][i] = row["values"][i][1:]
    got, _ = measure(doc, report, page)
    check(
        got["wrong"] == got["sign_only"] == got["physical_wrong_polarity"] == 1, "Missed inversion"
    )
    table["columns"][i] = ["Different measure"]
    got, _ = measure(doc, report, page)
    check(
        got["physical_wrong_polarity"] == 1 and got["wrong"] == 0 and got["outside"] > 0,
        "Wrong-key inversion",
    )
    report, page = ideal(doc)
    row = report["tables"][0]["rows"][0]
    row["word_ids"][0], row["word_ids"][1] = row["word_ids"][1], row["word_ids"][0]
    got, _ = measure(doc, report, page)
    check(
        got["exact"] == got["strict_exact"] + 2 and got["physical_wrong_owner"] == 2,
        "Crossed amount references",
    )
    report["tables"][0]["rows"].append(row)
    got, _ = measure(doc, report, page)
    check(got["multiple"] == got["physical_duplicate"] == 9, "Repeated claims")
    report, page = ideal(doc)
    row = report["tables"][0]["rows"][0]
    row["prefix"] = "9999"
    got, _ = measure(doc, report, page)
    check(got["outside"] == got["unassigned"] == 9, "Wrong printed line")
    report, page = ideal(doc)
    report["tables"][0]["columns"][3] = ["Q1"]
    got, _ = measure(doc, report, page)
    supplied = sum(values[3] is not None for _, values in doc["rows"])
    check(got["outside"] == got["unassigned"] == supplied, "Bare quarter")
    doc = next(
        d
        for d in key.values()
        if d["family"] == "investment" and any(None in vals for _, vals in d["rows"])
    )
    report, page = ideal(doc)
    rows = report["tables"][0]["rows"]
    row = next(r for r in rows if None in r["values"])
    row["values"][row["values"].index(None)] = "0"
    got, _ = measure(doc, report, page)
    check(got["at_missing"] == got["missing_references"] == 1, "Invented suppressed value")
    report, page = ideal(doc)
    rows = report["tables"][0]["rows"]
    freq = Counter(r["label"] for r in rows)
    row = next(r for r in rows if freq[r["label"]] > 1 and None not in r["values"])
    row["prefix"] = ""
    got, _ = measure(doc, report, page)
    check(got["unassigned"] == got["outside"] == 9, "Ambiguous duplicate label")
    print("Oracle, line, heading, sign, duplicate, support and suppression tests passed.")


if __name__ == "__main__":
    main()
