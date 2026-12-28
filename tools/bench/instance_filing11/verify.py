"""Verify signed physical account ownership, subtotal chains and combined statements."""

import json
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Zero-based offsets across each full printed statement. Three activity
# subtotals, net movement, opening and closing. c4 spans two pages.
POSITIONS = {
    "c0": (13, 19, 26, 27, 28, 29),
    "c1": (15, 28, 39, 40, 41, 42),
    "c2": (16, 32, 43, 44, 45, 46),
    "c3": (6, 12, 18, 19, 20, 21),
    "c4": (15, 23, 35, 36, 37, 38),
    "c5": (19, 28, 40, 41, 42, 43),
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

            for a, b in [(0, op), (op + 1, inv), (inv + 1, fin)]:
                require(subtotal(a, b) == get(b), ("Activity sum", name, j, a, b))
                checks.update(subtotals=1)
            require(get(op) + get(inv) + get(fin) == get(net), ("Movement", name, j))
            require(get(opening) + get(net) == get(closing), ("Closing", name, j))
            checks.update(movement=1, closing=1)
            if j < 2:
                require(get(opening) == value(name, closing, j + 1), ("Carry", name, j))
                checks.update(carry=1)
            if name == "c4":
                require(get(39) + get(40) == get(41) == get(opening), "Beginning cash components")
                require(get(42) + get(43) == get(44) == get(closing), "Ending cash components")
                checks.update(composition=2)
            if name == "c5":
                require(get(44) + get(45) + get(46) == get(47) == get(closing), "Cash components")
                checks.update(composition=1)
    for col in range(3):
        require(value("c2", 0, col) == value("c3", 0, col), "Parent income")
        require(value("c2", 46, col) != value("c3", 21, col), "Parent closing cash")
        checks.update(shared_income=1, different_closing=1)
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
            caption = [normalized(line) for line in page.get_text(sort=True).splitlines()[:9]]
            words = page.get_text("words")
            text[key] = normalized(" ".join(w[4] for w in words))
            require(normalized(s["entity"]) in caption, ("Issuer", key, caption))
            spec = s["panels"][int(pg) - 1] if pg else s
            head = [w for w in words if w[1] < spec["y"][0]]
            scales = [w for w in head if normalized(w[4]) == s["unit"]]
            require(len(scales) == 1, ("Unit", key))
            for year, x1, x2 in zip(
                s["years"], spec["cuts"], spec["cuts"][1:] + [page.rect.width], strict=True
            ):
                matches = [w for w in head if w[4] == year and x1 < (w[0] + w[2]) / 2 < x2]
                require(len(matches) == 1, ("Period", key, year))
                dy = scales[0][1] - matches[0][1]
                require(dy > 3.5 if key == "c0" else abs(dy) < 3.5, ("Scale line", key, dy))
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
