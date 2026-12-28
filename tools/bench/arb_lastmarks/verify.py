"""Reconstruct the signed reference from actual vector rules and Poppler tokens."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

import pymupdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_counter.verify import words  # noqa: E402
from forensics_sign_check.score import inside  # noqa: E402

# isort: split
from score import exact_slots, paired, polarity, require, targets, trial  # noqa: E402


def verify(root):
    docs = trial(root)
    twin = {}
    total = Counter()
    exact = {}
    for name, d in docs.items():
        path = root / "pdfs" / (name + ".pdf")
        with pymupdf.open(path) as pdf:
            page = pdf[0]
            text = [s for s in page.read_contents().splitlines() if b"Tj" in s]
            lines = [seg for item in page.get_drawings() for seg in item["items"]]
            bars = sorted(a.y for _, a, b in lines if a.y == b.y)
            rails = sorted(a.x for _, a, b in lines if a.x == b.x)
        tokens = words(path)
        if d["case"] != "inline":
            key = d["case"], d["design"], d["rule"]
            if key in twin:
                old = twin[key]
                require(old[:3] == (text, tokens, rails), "Text or vertical intervention")
                moved = [j for j, (a, b) in enumerate(zip(old[3], bars, strict=True)) if a != b]
                require(moved == [2, 4, 6, 8, 10, 12], "Unexpected changed borders")
            else:
                twin[key] = (text, tokens, rails, bars)
        require(len(bars) == 14, "Damaged row geometry")
        body = d["pages"][0]

        def literal(box, source=tokens):
            return "".join(source[i]["text"] for i in sorted(inside(source, box)))

        for item in body["labels"]:
            require(literal(item["box"]) == item["text"].replace(" ", ""), "Label mismatch")
        for item in body["empty"]:
            require(literal(item["box"]) == ("-" if item["marker"] else ""), "Bad empty cell")
        n = max(a["pos"][2] for a in body["amounts"]) + 1
        heads = [None] * n
        rows = [dict(values=[None] * n, word_ids=[[] for _ in heads]) for _ in range(12)]
        for (_, r, j), t in targets(d).items():
            box = t["box"]
            require(box[1::2] == bars[r + 1 : r + 3], "Changed row boundary")
            if d["rule"] == "full":
                require(box[::2] == rails[j + 1 : j + 3], "Changed column boundary")
            raw = literal(box)
            require(raw == t["printed"], "Printed token mismatch")
            num = Decimal(raw.strip("-")) * (-1 if "-" in raw else 1)
            require(num == Decimal(t["decimal"]), "Sign disagreement")
            heads[j] = t["path"]
            row = rows[r]
            row["label"] = t["label"]
            row["word_ids"][j] = sorted(inside(tokens, box))
            row["values"][j] = str(num)
        ideal = dict(tables=[dict(id="ideal", columns=heads, rows=rows, page=1)])
        layout = dict(pages=[dict(number=1, words=tokens)])
        slots, _ = exact_slots(d, layout, ideal)
        out = polarity(d, layout, ideal)
        require(len(slots) == out["strict_exact"] == len(targets(d)), "Ideal disagreement")
        exact[name] = slots
        total.update(out)
        _, r, j = next(pos for pos, t in targets(d).items() if t["negative"])
        bad = deepcopy(ideal)
        row = bad["tables"][0]["rows"][r]
        row["word_ids"][j] = [i for i in row["word_ids"][j] if tokens[i]["text"] != "-"]
        row["values"][j] = row["values"][j].removeprefix("-")
        damage = polarity(d, layout, bad)
        require(
            damage["negative_sign_flip_only"] == damage["negative_invalid_evidence"] == 1,
            "Lost mark credited",
        )
        row["values"][j] = None
        require(polarity(d, layout, bad)["negative_unclaimed"] == 1, "Lost amount")
        bad = deepcopy(ideal)
        bad["tables"][0]["rows"][r]["label"] = rows[r ^ 1]["label"]
        require(polarity(d, layout, bad)["wrong_owner"] > 0, "Wrong row accepted")
    wanted = dict(
        documents=32, targets=1248, negative_targets=424, strict_exact=1248, placeholders=96
    )
    require(all(total[k] == v for k, v in wanted.items()), "Totals")
    combined = paired(docs, exact)
    require(
        combined["static_flip"]["both_exact"] == 318
        and combined["inline_flip"]["both_exact"] == 106,
        "Unexpected transitions",
    )
    print(json.dumps(dict(ideal=wanted, twins=combined), sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
