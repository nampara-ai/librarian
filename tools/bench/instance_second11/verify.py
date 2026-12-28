"""Verify signed physical account ownership, subtotal chains and combined statements."""

import json
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

# Physical offsets, including the exchange rate adjustments before net movement.
POSITIONS = {
    "w0": (17, 21, 29, 31, 32, 33),
    "w1": (12, 17, 31, 33, 34, 35),
    "w2": (2, 8, 16, 17, 18, 19),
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
            change = get(op) + get(inv) + get(fin)
            if net == fin + 2:
                require(get(fin + 1) != 0, "Empty FX adjustment")
                change += get(fin + 1)
                checks.update(fx_adjustments=1)
            require(change == get(net), ("Movement", name, j))
            require(get(opening) + get(net) == get(closing), ("Closing", name, j))
            checks.update(movement=1, closing=1)
            if j < 2:
                require(get(opening) == value(name, closing, j + 1), ("Carry", name, j))
                checks.update(carry=1)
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
                require(dy > 3.5 if key == "w2" else abs(dy) < 3.5, ("Scale line", key, dy))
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
    return dict(counts=counts, checks=check_identity(rows))


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), indent=2, sort_keys=True))
