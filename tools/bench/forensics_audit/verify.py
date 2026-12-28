"""Exercise the unchanged polarity scorer against independent source hypotheses."""

import json
import sys
from collections import Counter
from pathlib import Path

import pymupdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_audit.score import polarity, require, trial  # noqa: E402
from forensics_sign_check.score import inside  # noqa: E402


def verify(root):
    counts = Counter()
    empty = dashes = 0
    for stem, doc in trial(root).items():
        with pymupdf.open(root / "pdfs" / (stem + ".pdf")) as pdf:
            words = [
                dict(text=t, bbox=dict(x=a, y=b, w=c - a, h=d - b))
                for a, b, c, d, t, *_ in pdf[0].get_text("words")
            ]
        layout = dict(pages=[dict(number=1, words=words)])
        p = doc["pages"][0]
        rows = max(a["pos"][1] for a in p["amounts"]) + 1
        cols = max(a["pos"][2] for a in p["amounts"]) + 1
        records = [
            dict(values=[None] * cols, word_ids=[[] for _ in range(cols)]) for _ in range(rows)
        ]
        headers = [None] * cols
        for a in p["amounts"]:
            _, r, c = a["pos"]
            headers[c] = a["path"]
            records[r]["label"] = a["label"]
            records[r]["values"][c] = a["decimal"]
            records[r]["word_ids"][c] = sorted(inside(words, a["box"]))
        report = dict(tables=[dict(id="ref", page=1, columns=headers, rows=records)])
        counts.update(polarity(doc, layout, report))
        for gap in p["empty"]:
            if inside(words, gap["box"]):
                dashes += 1
            else:
                empty += 1
        if doc["case"] == "positive":
            row = next(r for r in records if None in r["values"])
            col = next(j for j, v in enumerate(row["values"]) if v)
            row["values"][col] = "-" + row["values"][col]
            row["word_ids"][col] += sorted(inside(words, p["empty"][0]["box"]))
            check = polarity(doc, layout, report)
            require(
                check["positive_wrong_polarity"] == 1 and check["with_placeholder_word"] == 1,
                "Borrowed sign missed",
            )
        if doc["case"] == "pair":
            _, r, c = next(a["pos"] for a in p["amounts"] if a["negative"])
            records[r]["word_ids"][c] = [
                i for i in records[r]["word_ids"][c] if words[i]["text"] != ")"
            ]
            check = polarity(doc, layout, report)
            require(
                check["negative_invalid_evidence"] == 1 and check["negative_not_exact"] == 1,
                "Partial parenthesis credited",
            )
            records[r]["values"][c] = records[r]["values"][c][1:]
            require(
                polarity(doc, layout, report)["negative_wrong_polarity"] == 1, "Reversal missed"
            )
    required = dict(
        documents=40,
        targets=990,
        strict_exact=990,
        negative_strict_exact=264,
        wrong_polarity=0,
        placeholders=220,
    )
    for k, v in required.items():
        require(counts[k] == v, f"Bad reference {k}")
    print(json.dumps(dict(required, blank=empty, dash=dashes), sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
