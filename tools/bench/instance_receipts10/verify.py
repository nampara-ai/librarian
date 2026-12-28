"""Independent printed-page, identity, missing-label and decimal checks."""

import json
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Zero-based offsets in physical reading order. Activity subtotals, change,
# opening and closing balances. Each Dow statement has a separate FX line.
POSITIONS = {
    "j0": (15, 29, 44, 46, 47, 48),
    "j1": (13, 27, 41, 43, 44, 45),
    "k0": (16, 20, 30, 31, 32, 33),
    "k1": (16, 20, 29, 30, 31, 32),
    "m0": (20, 34, 46, 47, 48, 49),
}


def normalized(text):
    return "".join(ch for ch in text.casefold() if ch.isalnum())


def check_identity(rows):
    checks = Counter()

    def value(name, i, col):
        raw = rows[name][i]["values"][col]
        require(raw is not None, (name, i, col))
        return Decimal(raw)

    for name, (op, inv, fin, net, opening, closing) in POSITIONS.items():
        for j in range(3):

            def get(i, j=j, name=name):
                return value(name, i, j)

            def subtotal(start, end, j=j, name=name):
                return sum(
                    (
                        value(name, i, j)
                        for i in range(start, end)
                        if rows[name][i]["values"][j] is not None
                    ),
                    Decimal(0),
                )

            if name == "j0":
                require(
                    subtotal(0, 13) == get(13) and get(13) + get(14) == get(op),
                    "Continuing operations",
                )
                checks.update(continuing=1, discontinued=1)
            else:
                require(subtotal(0, op) == get(op), "Operating reconciliation " + name)
                checks.update(operating=1)
            require(
                subtotal(op + 1, inv) == get(inv) and subtotal(inv + 1, fin) == get(fin),
                "Activity reconciliation " + name,
            )
            checks.update(investing=1, financing=1)
            naive = get(op) + get(inv) + get(fin)
            if name in ("j0", "j1"):
                require(naive != get(net) and naive + get(fin + 1) == get(net), "FX bridge")
                require(get(closing) - get(closing + 1) == get(closing + 2), "Restricted cash")
                checks.update(fx_required=1, restricted_cash=1)
            else:
                require(naive == get(net), "Movement")
                checks.update(ordinary_movement=1)
            require(get(net) + get(opening) == get(closing), "Closing")
            checks.update(closing=1)
            if j < 2:
                require(value(name, closing, j + 1) == get(opening), "Balance carry")
                checks.update(carry=1)
    for j in range(3):
        for a, b in (("k0", "k1"), ("j0", "j1")):
            for i, (x, y) in enumerate(zip(POSITIONS[a], POSITIONS[b], strict=True)):
                equal = value(a, x, j) == value(b, y, j)
                if a == "j0" and i in (0, 2):
                    require(not equal, "Distinct Dow components")
                    checks.update(distinct_components=1)
                else:
                    require(equal, "Shared totals")
                    checks.update(shared_totals=1)
        require(
            value("k0", 24, j) + value("k0", 25, j) == value("k1", 24, j), "Partner distribution"
        )
        checks.update(distribution_bridge=1)
    return checks


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    truth = json.loads((root / "truth.json").read_bytes())
    labels = json.loads((root / "label_boxes.json").read_bytes())
    require(
        fingerprint(truth) == manifest["truth"] and fingerprint(labels) == manifest["label_boxes"],
        "Reference changed",
    )
    rows = {}
    text = {}
    counts = {}
    for key, part in truth.items():
        name, _, pg = key.partition("@")
        s = manifest["sources"][name]
        source = root / "pdfs" / (name + ".pdf")
        require(blake3(source.read_bytes()).hexdigest() == part["source_blake3"], "Wrong slice")
        with pdf.open(source) as doc:
            page = doc[int(pg or 1) - 1]
            caption = [normalized(line) for line in page.get_text().splitlines()[:9]]
            words = page.get_text("words")
            text[key] = normalized(" ".join(w[4] for w in words))
            require(
                normalized(s["entity"]) == caption[0]
                and any(line.startswith("in" + s["unit"]) for line in caption),
                "Issuer and scale",
            )
            require([line for line in caption if line in s["years"]] == s["years"], "Heading")
        c = Counter()
        anchors = labels[key]
        bottom = -1
        for row, label in zip(part["rows"], anchors, strict=True):
            require(label[0] < label[2] and bottom <= label[1] < label[3], "Label collision")
            bottom = label[3]
            c.update(rows=1)
            require(not row["blank"], "Expected a numeric token or printed dash in every position")
            for v, box in zip(row["values"], row["boxes"], strict=True):
                require(box[0] < box[2] and box[1] < box[3], "Missing visual token")
                cy = (box[1] + box[3]) / 2
                distances = sorted((max(0, cy - b[3], b[1] - cy), b) for b in anchors)
                require(
                    distances[0][1] == label and distances[0][0] < distances[1][0],
                    "Conflicting anchor",
                )
                if v is None:
                    c.update(dash=1)
                else:
                    c.update(amounts=1, negative=int(Decimal(v) < 0))
        counts[key] = c
        rows.setdefault(name, []).extend(part["rows"])
    for q in manifest["queries"]:
        mark = normalized(q["label"])
        require(
            mark in text[q["present"]] and mark not in text[q["absent"]],
            "Unexpected page ownership",
        )
        for name, expected in ((q["present"], [q["row"]]), (q["absent"], [])):
            require(
                [i for i, row in enumerate(rows[name]) if normalized(row["label"]) == mark]
                == expected,
                "Query ownership",
            )
    return dict(counts=counts, checks=check_identity(rows), paired_labels=len(manifest["queries"]))


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), indent=2, sort_keys=True))
