"""Check actual borders, text placement and the scorer on ideal and damaged transcripts."""

import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

import pymupdf
from score import exact_slots, paired, polarity, require, targets, trial

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_counter.verify import words  # noqa: E402
from forensics_sign_check.score import inside  # noqa: E402


def geometry(path):
    # Read actual vector lines and physical text commands, independent of
    # the coordinates in the generated answer key.
    with pymupdf.open(path) as pdf:
        page = pdf[0]
        rails = []
        bars = []
        for segment in page.get_drawings():
            require(segment["width"] > 0, "Invisible stroke")
            for kind, a, b in segment["items"]:
                require(kind == "l", "Unexpected drawing")
                if a.x == b.x:
                    rails.append((a.x, a.y, b.y))
                elif a.y == b.y:
                    bars.append(a.y)
                else:
                    raise ValueError("Oblique stroke")
        text = [line for line in page.read_contents().splitlines() if b"Tj" in line]
    rails.sort()
    bars.sort()
    top, split, body = bars[:3]
    bottom = bars[-1]
    edges = [x for x, y, z in rails if y <= body and z == bottom]
    upper = [x for x, y, z in rails if y == top and z == bottom][1:]
    require(len(edges) == 8 and len(upper) == 4 and text, "Missing boundaries")
    return (edges, upper, top, split, body, bottom), text


def ideal(doc, tokens, g):
    edges, upper, top, split, body, bottom = g

    def read(box):
        return sorted(inside(tokens, box))

    def caption(box):
        return " ".join(tokens[k]["text"] for k in read(box))

    columns = []
    rows = []
    source = targets(doc)
    spares = {tuple(t["pos"]): t for t in doc["pages"][0]["empty"]}
    dashes = []
    for lo, hi in zip(edges[1:-1], edges[2:], strict=True):
        pair = [(a, b) for a, b in zip(upper[:-1], upper[1:], strict=True) if a <= lo < hi <= b]
        require(len(pair) == 1, "Missing caption")
        a, b = pair[0]
        columns.append([caption([a, top, b, split]), caption([lo, split, hi, body])])
    for r in range(8):
        start = body + (bottom - body) * r / 8
        end = body + (bottom - body) * (r + 1) / 8
        label = caption([edges[0], start, edges[1], end])
        row = dict(label=label, word_ids=[], values=[])
        for j, path in enumerate(columns):
            where = (1, r, j)
            literal_or_empty = source[where] if where in source else spares[where]
            require(
                literal_or_empty["label"] == label and literal_or_empty["path"] == path,
                "Changed label",
            )
            rectangle = [edges[j + 1], start, edges[j + 2], end]
            require(rectangle == literal_or_empty["box"], "Changed boundary")
            ids = read(rectangle)
            raw = "".join(tokens[k]["text"] for k in ids)
            if where in spares:
                require(raw == ("-" if spares[where]["marker"] else ""), "Unavailable mark")
                dashes.extend(ids)
                amount = None
            else:
                require(raw == source[where]["printed"], f"Changed literal {raw}")
                stripped = raw.replace("$", "").replace(",", "")
                negative = stripped.startswith(("-", "(")) or stripped.endswith("-")
                amount = Decimal(stripped.strip("-()")) * (-1 if negative else 1)
                require(amount == Decimal(source[where]["decimal"]), "Changed polarity")
                amount = str(amount)
            row["word_ids"].append(ids)
            row["values"].append(amount)
        rows.append(row)
    require(dashes, "Missing dash challenge")
    return dict(tables=[dict(id="base", page=1, columns=columns, rows=rows)]), dashes


def probes(doc, tokens, report, dashes):
    layout = dict(pages=[dict(number=1, words=tokens)])
    base = deepcopy(report["tables"][0])
    out = polarity(doc, layout, report)
    slots, _ = exact_slots(doc, layout, report)
    require(out["strict_exact"] == len(slots) == len(targets(doc)), "Unexpected ideal loss")

    def test(temp):
        return polarity(doc, layout, temp)

    def mutate(pos, value):
        _, r, c = pos
        damaged = deepcopy(report)
        damaged["tables"][0]["rows"][r]["values"][c] = value
        return damaged

    pos = next(k for k, v in targets(doc).items() if v["negative"])
    _, r, c = pos
    wrong = mutate(pos, str(-Decimal(targets(doc)[pos]["decimal"])))
    require(test(wrong)["negative_wrong_polarity"] == 1, "Lost inversion")
    require(test(mutate(pos, None))["negative_unclaimed"] == 1, "Lost abstention")
    missing = doc["pages"][0]["empty"][0]["pos"]
    require(test(mutate(missing, "0"))["placeholder_claims"] == 1, "Invented zero")
    shuffled = deepcopy(report)
    columns = shuffled["tables"][0]["columns"]
    a, b = next(
        (i, j)
        for i, x in enumerate(columns)
        for j, y in enumerate(columns)
        if i < j and x[1] == y[1]
    )
    columns[a], columns[b] = columns[b], columns[a]
    count = sum(t["pos"][2] in (a, b) for t in doc["pages"][0]["amounts"])
    require(test(shuffled)["wrong_owner"] == count, "Swapped parent")
    damaged = deepcopy(report)
    pos = next(k for k, v in targets(doc).items() if not v["negative"])
    _, p, q = pos
    damaged["tables"][0]["rows"][p]["word_ids"][q].append(dashes[0])
    require(test(damaged)["with_placeholder_word"] == 1, "Borrowed dash")
    if doc["case"] != "parent":
        dropped = deepcopy(report)
        row = dropped["tables"][0]["rows"][r]
        digits = [k for k in row["word_ids"][c] if tokens[k]["text"] != "-"]
        row["word_ids"][c] = digits
        require(test(dropped)["negative_invalid_evidence"] == 1, "Dropped mark")
        duplicate = deepcopy(report)
        extra = deepcopy(row)
        extra["values"] = [x if j == c else None for j, x in enumerate(extra["values"])]
        duplicate["tables"][0]["rows"].append(extra)
        require(test(duplicate)["strict_exact"] == len(slots) - 1, "Accepted second partial claim")
    require(base == report["tables"][0], "Mutated oracle")
    return out, slots


def verify(root):
    docs = trial(root)
    totals = Counter()
    results = {}
    pairs = {}
    for name, doc in docs.items():
        path = root / "pdfs" / (name + ".pdf")
        borders, text = geometry(path)
        tokens = words(path)
        k = doc["design"], doc["rule"], doc["case"]
        pairs.setdefault(k, {})[doc["side"]] = (borders, text, tokens)
        report, dashes = ideal(doc, tokens, borders)
        counts, results[name] = probes(doc, tokens, report, dashes)
        totals.update(counts)
    for (_, _, case), siblings in pairs.items():
        (a, s, u), (b, t, v) = siblings["first"], siblings["second"]
        require(s == t and u == v, "Changed glyphs")
        require(a[2:] == b[2:], "Changed horizontal limits")
        require(
            (a[0] == b[0]) == (case == "parent") and (a[1] == b[1]) == (case != "parent"),
            "Changed wrong boundary",
        )
    matched = paired(docs, results)
    wanted = dict(sign=336, parent=52, stable=252)
    require(all(matched[k]["both_exact"] == n for k, n in wanted.items()), "Unexpected pair count")
    expected = dict(
        documents=32, targets=1280, strict_exact=1280, negative_targets=440, placeholders=256
    )
    require(all(totals[k] == v for k, v in expected.items()), "Unexpected total")
    print(json.dumps(dict(ideal=expected, paired=wanted), sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
