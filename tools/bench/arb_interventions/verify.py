"""Check all Poppler body positions against the key and exercise damaged transcripts."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from score import exact_slots, matched, polarity, require, targets, trial

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_counter.verify import words  # noqa: E402
from forensics_sign_check.score import inside  # noqa: E402


def read(doc, tokens):
    def ids(b):
        return sorted(inside(tokens, b))

    def text(b):
        return "".join(tokens[i]["text"] for i in ids(b))

    page = doc["pages"][0]
    for box in page["labels"]:
        require(text(box["box"]) == box["text"].replace(" ", ""), "Changed caption")
    column_count = max(t["pos"][2] for t in page["amounts"]) + 1
    heads = [None] * column_count
    rows = [dict(values=[None] * column_count, word_ids=[[] for _ in heads]) for _ in range(10)]
    marks = []
    for miss in page["empty"]:
        require(text(miss["box"]) == ("-" if miss["marker"] else ""), "Changed placeholder")
        marks.extend(ids(miss["box"]))
    positions = {}
    for position, t in targets(doc).items():
        _, r, c = position
        b = t["box"]
        raw = text(b)
        require(raw == t["printed"], "Printed literal mismatch")
        scalar = raw.replace("$", "").replace(",", "")
        negative = scalar.startswith(("(", "-")) or scalar.endswith("-")
        value = Decimal(scalar.strip("()-+")) * (-1 if negative else 1)
        require(
            negative == t["negative"] and value == Decimal(t["decimal"]),
            "Sign disagreement",
        )
        require(heads[c] in (None, t["path"]), "Heading collision")
        heads[c] = t["path"]
        row = rows[r]
        require(row.setdefault("label", t["label"]) == t["label"], "Stub collision")
        row["word_ids"][c] = ids(b)
        row["values"][c] = str(value)
        cores = [tokens[i]["bbox"] for i in ids(b) if any(ch.isdigit() for ch in tokens[i]["text"])]
        require(len(cores) == 1, "Missing digit core")
        # An inline minus changes the start of a token. The right edge
        # and the digit baseline remain fixed for the same cell.
        core = cores[0]
        positions[position] = (
            round(core["x"] + core["w"], 2),
            round(core["y"], 2),
            abs(value),
            tuple(heads[c]),
            row["label"],
        )
    require(all(heads), "Empty column")
    return (
        dict(tables=[dict(page=1, id="oracle", columns=heads, rows=rows)]),
        marks,
        positions,
    )


def verify(root):
    key = trial(root)
    summary = Counter()
    exact = {}
    shared = {}
    for name, d in key.items():
        tokens = words(root / "pdfs" / (name + ".pdf"))
        layout = dict(pages=[dict(number=1, words=tokens)])
        ideal, marks, positions = read(d, tokens)
        family = d["design"], d["rule"]
        require(
            shared.setdefault(family, positions) == positions,
            "Moving baseline or value",
        )
        out = polarity(d, layout, ideal)
        slots, _ = exact_slots(d, layout, ideal)
        require(
            len(slots) == len(positions) == out["strict_exact"],
            "Ideal score disagreement",
        )
        exact[name] = slots
        summary.update(out)
        challenged = deepcopy(ideal)
        _, r, c = next(pos for pos, t in targets(d).items() if not t["negative"])
        row = challenged["tables"][0]["rows"][r]
        row["word_ids"][c].extend(marks[:1])
        row["values"][c] = "-" + row["values"][c]
        m = polarity(d, layout, challenged)
        require(
            m["positive_wrong_polarity"] == m["with_placeholder_word"] == 1,
            "Borrowed dash",
        )
        missing = deepcopy(ideal)
        missing["tables"][0]["rows"][r]["values"][c] = None
        require(polarity(d, layout, missing)["positive_unclaimed"] == 1, "Omission")
        bad = deepcopy(ideal)
        bad["tables"][0]["columns"].reverse()
        require(polarity(d, layout, bad)["wrong_owner"] > 0, "Wrong period undetected")
        if d["case"] in ("raised", "lowered", "distant", "parentheses"):
            damaged = deepcopy(ideal)
            _, r, c = next(pos for pos, t in targets(d).items() if t["negative"])
            row = damaged["tables"][0]["rows"][r]
            row["word_ids"][c] = [
                i for i in row["word_ids"][c] if any(ch.isdigit() for ch in tokens[i]["text"])
            ]
            row["values"][c] = row["values"][c].removeprefix("-")
            counts = polarity(d, layout, damaged)
            require(
                counts["negative_invalid_evidence"] == counts["negative_sign_flip_only"] == 1,
                "Omitted sign",
            )
            extra = deepcopy(ideal["tables"][0]["rows"][r])
            extra["values"] = [v if j == c else None for j, v in enumerate(extra["values"])]
            damaged["tables"][0]["rows"].append(extra)
            require(
                polarity(d, layout, damaged)["strict_exact"] == len(slots) - 1,
                "Partial duplicate",
            )
    wanted = dict(
        documents=36,
        targets=1224,
        strict_exact=1224,
        negative_targets=340,
        placeholders=216,
    )
    require(all(summary[k] == v for k, v in wanted.items()), "Changed panel")
    require(matched(key, exact)["all_six"]["all_exact"] == 204, "Missing paired cell")
    print(json.dumps(wanted, sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
