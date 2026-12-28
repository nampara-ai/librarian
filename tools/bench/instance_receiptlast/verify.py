"""Verify split signs, embedded dollar amounts and cash flow controls."""

import json
import sys
from collections import Counter
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, require

SUBTOTALS = {
    "t0": (18, 29, 46, 47, 48, 49),
    "t1": (16, 23, 36, 37, 38, 39),
    "t2": (12, 17, 26, 27, 28, 29),
}


def normalized(s):
    return "".join(i for i in s.casefold() if i.isalnum())


def verify_amounts(name, rows, checks):
    op, inv, fin, movement, opening, closing = SUBTOTALS[name]
    for j in range(3):

        def value(i, j=j):
            return Decimal(rows[i]["values"][j])

        for start, end in ((0, op), (op + 1, inv), (inv + 1, fin)):
            require(
                sum(value(i) for i in range(start, end) if rows[i]["values"][j] is not None)
                == value(end),
                ("Subtotal", name, j, start, end),
            )
            checks.update(subtotals=1)
        result = value(op) + value(inv) + value(fin)
        require(result == value(movement), "Net movement")
        require(value(opening) + result == value(closing), "Closing")
        checks.update(movement=1, closing=1)
        if j < 2:
            require(value(opening) == Decimal(rows[closing]["values"][j + 1]), "Opening carry")
            checks.update(carry=1)


def main(root):
    manifest = json.loads(MANIFEST.read_bytes())
    truth = json.loads((root / "truth.json").read_bytes())
    labels = json.loads((root / "label_boxes.json").read_bytes())
    require(
        fingerprint(truth) == manifest["truth"] and fingerprint(labels) == manifest["label_boxes"],
        "Reference changed",
    )
    checks = Counter()
    counts = {}
    for name, s in manifest["sources"].items():
        path = root / "pdfs" / (name + ".pdf")
        require(
            blake3(path.read_bytes()).hexdigest() == truth[name]["source_blake3"], "Wrong source"
        )
        with pdf.open(path) as src:
            page = src[0]
            require(
                normalized(s["entity"])
                in {normalized(t) for t in page.get_text(sort=True).splitlines()[:8]},
                "Issuer",
            )
            body = page.get_text("words")

            def top(w):
                return w[1]

            header = [w for w in body if top(w) < s["y"][0]]
            units = [w for w in header if normalized(w[4]) == s["unit"]]
            require(len(units) == 1, "Scale")
            years = [
                next(w for w in header if w[4] == year and left < (w[0] + w[2]) / 2 < right)
                for year, left, right in zip(
                    s["years"], s["cuts"], s["cuts"][1:] + [page.rect.width], strict=True
                )
            ]
            require([w[0] for w in years] == sorted(w[0] for w in years), "Headings out of order")
            if name == "t2":
                require(all(top(w) > top(units[0]) + 3.5 for w in years), "Above scale")
                checks.update(above_pages=1)
            else:
                require(all(top(w) + 3.5 < top(units[0]) for w in years), "Scale below heading")
                checks.update(below_pages=1)
            source = normalized(page.get_text())
            for q in manifest["queries"]:
                if name in (q["present"], q["absent"]):
                    require(
                        (normalized(q["label"]) in source) == (q["present"] == name),
                        "Missing label",
                    )
        rows = truth[name]["rows"]
        verify_amounts(name, rows, checks)
        c = Counter()
        for row, box in zip(rows, labels[name], strict=True):
            require(not row["blank"], "Unexpected empty position")
            c.update(rows=1)
            for value, rect in zip(row["values"], row["boxes"], strict=True):
                y = (rect[1] + rect[3]) / 2
                nearest = sorted((max(b[1] - y, y - b[3], 0), b) for b in labels[name])
                require(nearest[0][1] == box and nearest[0][0] < nearest[1][0], "Ambiguous anchor")
                if value is None:
                    c.update(dash=1)
                else:
                    c.update(amounts=1, negative=int(Decimal(value) < 0))

                    if Decimal(value) < 0:
                        c.update(
                            detached=int(
                                any(
                                    w[4] == ")"
                                    and rect[0] - 1 <= (w[0] + w[2]) / 2 <= rect[2] + 1
                                    and rect[1] - 1 <= (w[1] + w[3]) / 2 <= rect[3] + 1
                                    for w in body
                                )
                            )
                        )
        if name in ("t0", "t1"):
            require(c["detached"] == c["negative"] > 0, "Detached sign")
        counts[name] = c
    for q in manifest["queries"]:
        require(truth[q["present"]]["rows"][q["row"]]["label"] == q["label"], "Different account")

    r = truth["t2"]["rows"][30]
    require(
        "$0, $0, and $44," in r["label"] and r["values"] == ["18335", "21671", "17361"],
        "Disclosure label",
    )
    require(all(labels["t2"][30][2] < rect[0] for rect in r["boxes"]), "Label crosses into cell")
    checks.update(embedded_quantities=3)
    return dict(counts=counts, checks=checks)


if __name__ == "__main__":
    print(json.dumps(main(Path(sys.argv[1])), sort_keys=True, indent=2))
