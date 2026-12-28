"""Validate each printed amount with Poppler and then exercise the sign oracle."""

import json
import subprocess
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

from lxml import etree as ET
from score import polarity, require, trial

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_sign_check.score import inside  # noqa: E402


def words(path):
    raw = subprocess.check_output(["pdftotext", "-bbox", str(path), "-"])
    result = []
    for t in ET.fromstring(
        raw, parser=ET.XMLParser(resolve_entities=False, no_network=True)
    ).findall(".//{*}word"):
        x, y, r, z = [float(t.attrib[k]) for k in ("xMin", "yMin", "xMax", "yMax")]
        result.append(dict(text=t.text, bbox=dict(x=x, y=y, w=r - x, h=z - y)))
    return sorted(result, key=lambda w: w["bbox"]["x"])


def test_doc(doc, tokens):
    layout = dict(pages=[dict(number=1, words=tokens)])
    page = doc["pages"][0]
    heads = [None] * 6
    rows = [dict(values=[None] * 6, word_ids=[[] for _ in range(6)]) for _ in range(8)]
    for target in page["amounts"]:
        _, r, c = target["pos"]
        ids = sorted(inside(tokens, target["box"]))
        raw = "".join(tokens[i]["text"] for i in ids)
        require(raw == target["printed"], "Different printed literal")
        sign = -1 if raw.startswith(("-", "(")) or raw.endswith("-") else 1
        value = Decimal(raw.strip("-()").replace(",", "")) * sign
        require(value == Decimal(target["decimal"]), "Different amount")
        require(heads[c] in (None, target["path"]), "Header collision")
        require(rows[r].get("label", target["label"]) == target["label"], "Stub collision")
        heads[c] = target["path"]
        rows[r]["label"] = target["label"]
        rows[r]["word_ids"][c] = ids
        rows[r]["values"][c] = target["decimal"]
    spare = []
    for e in page["empty"]:
        ids = inside(tokens, e["box"])
        require(not ids or [tokens[i]["text"] for i in ids] == ["-"], "Unexpected placeholder")
        if ids:
            spare.extend(ids)
    require(len(spare) == 7, "Dash count")
    require(all(heads) and all("label" in r for r in rows), "Missing owner")
    report = dict(tables=[dict(id="m", page=1, columns=heads, rows=rows)])

    def test(which):
        return polarity(doc, layout, which)

    expected = test(report)
    require(expected["strict_exact"] == len(page["amounts"]), "Reference loss")
    # Keep every amount, source and leaf label. Exchange two parent
    # owners with the same printed leaf to challenge flattened comparison.
    bad = deepcopy(report)
    a, b = next(
        (i, j) for i, v in enumerate(heads) for j, w in enumerate(heads) if i < j and v[1] == w[1]
    )
    paths = bad["tables"][0]["columns"]
    paths[a], paths[b] = paths[b], paths[a]
    lost = sum(row["values"][j] is not None for row in rows for j in (a, b))
    measured = test(bad)
    require(measured["strict_exact"] == expected["strict_exact"] - lost, "Swapped parent credited")
    require(measured["wrong_owner"] == lost, "Missed wrong parent")
    if doc["case"] in ("paired", "loose"):
        bad = deepcopy(report)
        _, r, c = next(t["pos"] for t in page["amounts"] if t["negative"])
        row = bad["tables"][0]["rows"][r]
        row["word_ids"][c] = [
            k for k in row["word_ids"][c] if any(x.isdigit() for x in tokens[k]["text"])
        ]
        require(test(bad)["negative_invalid_evidence"] == 1, "Sign loss credited")
        row["values"][c] = row["values"][c].removeprefix("-")
        require(test(bad)["negative_sign_flip_only"] == 1, "Dropped negative")
    bad = deepcopy(report)
    _, r, c = next(t["pos"] for t in page["amounts"] if not t["negative"])
    row = bad["tables"][0]["rows"][r]
    row["word_ids"][c].append(spare[0])
    row["values"][c] = "-" + row["values"][c]
    result = test(bad)
    require(
        result["with_placeholder_word"] == result["positive_wrong_polarity"] == 1, "Borrowed dash"
    )
    return expected


def verify(root):
    totals = Counter()
    for name, doc in trial(root).items():
        totals.update(test_doc(doc, words(root / "pdfs" / (name + ".pdf"))))
    expected = dict(
        documents=36,
        targets=1260,
        strict_exact=1260,
        negative_strict_exact=297,
        placeholders=468,
        wrong_polarity=0,
    )
    for key, value in expected.items():
        require(totals[key] == value, "Bad reference measurement " + key)
    print(json.dumps(expected, sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
