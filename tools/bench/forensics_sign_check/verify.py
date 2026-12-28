"""Check ideal attribution and deliberate sign and placeholder errors."""

import json
import sys
from collections import Counter
from pathlib import Path

import pymupdf
from score import LOCK, inside, polarity, require, sha


def check(root):
    data = (root / "key.json").read_bytes()
    require(sha(data) == LOCK, "Wrong key")
    counts = Counter()
    for name, doc in json.loads(data).items():
        with pymupdf.open(root / "pdfs" / (name + ".pdf")) as pdf:
            words = [
                dict(text=t, bbox=dict(x=a, y=b, w=c - a, h=d - b))
                for a, b, c, d, t, *_ in pdf[0].get_text("words")
            ]
        layout = dict(pages=[dict(number=1, words=words)])
        page = doc["pages"][0]
        m = max(a["pos"][2] for a in page["amounts"]) + 1
        rows = [dict(values=[None] * m, word_ids=[[] for _ in range(m)]) for _ in range(7)]
        heads = [None] * m
        for a in page["amounts"]:
            _, r, c = a["pos"]
            rows[r]["label"] = a["label"]
            rows[r]["values"][c] = a["decimal"]
            rows[r]["word_ids"][c] = sorted(inside(words, a["box"]))
            heads[c] = a["path"]
        report = dict(tables=[dict(id="s", page=1, rows=rows, columns=heads)])
        expected = polarity(doc, layout, report)
        counts.update(expected)
        if doc["case"].endswith("_split"):
            _, r, c = next(a["pos"] for a in page["amounts"] if a["negative"])
            rows[r]["word_ids"][c] = [
                i for i in rows[r]["word_ids"][c] if any(x.isdigit() for x in words[i]["text"])
            ]
            altered = polarity(doc, layout, report)
            require(
                altered["negative_invalid_evidence"] == 1
                and altered["strict_exact"] == expected["strict_exact"] - 1,
                "Unsupported sign credited",
            )
            rows[r]["values"][c] = rows[r]["values"][c][1:]
            changed = polarity(doc, layout, report)
            require(
                changed["negative_sign_flip_only"] == 1 and changed["wrong_polarity"] == 1,
                "Missed negative inversion",
            )
            rows[r]["values"][c] = None
            require(polarity(doc, layout, report)["negative_unclaimed"] == 1, "Missed omission")
        if doc["case"] == "positive_dashes":
            blank = page["empty"][0]
            label = next(row for row in rows if row["label"] == blank["label"])
            j = heads.index(blank["path"])
            k = next(i for i, v in enumerate(label["values"]) if v)
            ids = sorted(inside(words, blank["box"]))
            label["word_ids"][k] += ids
            label["values"][k] = "-" + label["values"][k]
            changed = polarity(doc, layout, report)
            require(
                changed["positive_wrong_polarity"] == 1 and changed["with_placeholder_word"] == 1,
                "Borrowed sign",
            )
            label["word_ids"][j] = ids
            label["values"][j] = "0"
            require(polarity(doc, layout, report)["placeholder_claims"] == 1, "Invented zero")
    key = dict(
        documents=72,
        targets=1764,
        strict_exact=1764,
        negative_strict_exact=360,
        placeholders=252,
        wrong_polarity=0,
    )
    for metric, total in key.items():
        require(counts[metric] == total, f"Wrong reference count for {metric}")
    print(json.dumps(key, sort_keys=True))


if __name__ == "__main__":
    check(Path(sys.argv[1]))
