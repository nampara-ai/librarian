"""One predeclared transfer check on a public, natively typeset government table."""

import hashlib
import json
import sys
from collections import Counter
from pathlib import Path

SOURCE = (
    "https://education.kerala.gov.in/wp-content/uploads/2026/11/special-school-report-04112026.pdf"
)
SOURCE_SHA = "243f5ba128bec7bcf9aa464662d6f0a6a43344c287fafb12d4fd70f4b29b510c"

LOCK = Path(__file__).with_name("original-lock.sha256")
LOCK_SHA = "f78f5efd22f783278fe081ab06deba227189e1f8bed121e61a1d70aedfae9159"


def check_pin(filename):
    if sha(LOCK) != LOCK_SHA:
        raise ValueError("Unexpected preregistration receipt")
    hashes = {line.split()[1]: line.split()[0] for line in LOCK.read_text().splitlines()}
    if sha(filename) != hashes[filename]:
        raise ValueError(f"Different bytes for {filename}")


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def layout_labels():
    # Reproduce a manual transcription by assigning the publisher's
    # selectable text to fixed printed rectangles. No parser output is read.
    import pymupdf

    check_pin("kerala.pdf")
    with pymupdf.open("kerala.pdf") as doc:
        words = doc[37].get_text("words")
    xs = [92, 140, 252, 297, 340, 386, 433, 480, 520]
    ys = [61, 76, *range(100, 257, 12), 271]
    cells = []
    for r in range(16):
        for c in range(8):
            if (r == 0 and c not in {0, 1, 2, 5}) or (r == 1 and c < 2) or (r == 15 and c == 1):
                continue
            h = 2 if r == 0 and c < 2 else 1
            w = 3 if r == 0 and c in {2, 5} else 2 if r == 15 and c == 0 else 1
            text = " ".join(
                word[4]
                for word in words
                if xs[c] <= (word[0] + word[2]) / 2 < xs[c + w]
                and ys[r] <= (word[1] + word[3]) / 2 < ys[r + h]
            )
            cells.append((r, c, h, w, text, r < 2))
    if len(cells) != 121 or any(not x[4] for x in cells):
        raise ValueError("Unexpected source geometry")
    return cells


def prep():
    import pymupdf

    assert sha("kerala.pdf") == SOURCE_SHA
    doc = pymupdf.open("kerala.pdf")
    sub = pymupdf.open()
    sub.insert_pdf(doc, from_page=37, to_page=37)
    payload = sub.tobytes(no_new_id=True)
    Path("p38.pdf").write_bytes(payload)

    # Confirm a visually identical full page at 144 DPI.
    def raster(p):
        return hashlib.sha256(p.get_pixmap(dpi=144).samples).hexdigest()

    original = raster(doc[37])
    assert original == raster(pymupdf.open(stream=payload, filetype="pdf")[0])
    protocol = dict(
        source=SOURCE,
        source_sha256=SOURCE_SHA,
        page_number=38,
        extract_sha256=sha("p38.pdf"),
        rgb144_sha256=original,
        pymupdf=pymupdf.__version__,
        shape=[16, 8],
        selection="Kerala Directorate of General Education, Special School 2025-26. First complete district hosteller and day scholar table on page 38. Selected visually for intact closed rules, native text, two distinct three-column parent labels, and totals. Preserve the adjoining chart. This is one purposively selected example.",
        labels="Independent transcription of visible cells. Header membership comes from the two upper bands. All other cells are body or totals. Leaf labels preserve spelling. Whitespace runs are collapsed in cell text.",
        scorer="Match the table with largest intersection area covering at least half the printed table frame. Compare exact zero-based anchors, spans, cell text, header state and full tuples. Count extras. Unmatched table gets zero. Also check all six printed count columns and complete district rows.",
        cells=layout_labels(),
    )
    Path("p38.labels.json").write_text(json.dumps(protocol, indent=2) + "\n")
    check_pin("p38.pdf")
    check_pin("p38.labels.json")
    print("Prepared", protocol["extract_sha256"], len(protocol["cells"]), "cells")


def overlap(e):
    b = e["bbox"]
    return max(0, min(520.2, b["x"] + b["w"]) - max(92.2, b["x"])) * max(
        0, min(270.5, b["y"] + b["h"]) - max(61.3, b["y"])
    )


def assess(filename):
    check_pin("p38.labels.json")
    labels = json.loads(Path("p38.labels.json").read_text())
    expected = [tuple(c) for c in labels["cells"]]
    raw = json.loads(Path(filename).read_text())
    doc = raw.get("document", raw)
    tables = [e for e in doc["elements"] if e["role"] == "table"]
    target = max(tables, key=overlap, default=None)
    if target is None or overlap(target) < 0.5 * (520.2 - 92.2) * (270.5 - 61.3):
        target = {}
    actual = Counter(
        (
            c["row"],
            c["col"],
            c.get("rowspan", 1),
            c.get("colspan", 1),
            " ".join(c["text"].split()),
            c.get("header", False),
        )
        for c in target.get("cells", [])
    )
    gold = Counter(expected)

    def hit(g):
        return sum((actual & Counter(g)).values())

    def select(f):
        g = [c for c in gold if f(c)]
        return [hit(g), len(g)]

    shape = [target.get("rows", 0), target.get("cols", 0)]
    return dict(
        layout_sha256=sha(filename),
        tables_on_page=len(tables),
        shape=shape,
        exact_shape=shape == labels["shape"],
        actual_cells=sum(actual.values()),
        exact_cells=[hit(gold), len(gold)],
        extra_or_mismatched=sum((actual - gold).values()),
        grouped_parents=select(lambda c: c[0] == 0 and c[3] == 3),
        rowspan_stubs=select(lambda c: c[0] == 0 and c[2] == 2),
        leaf_labels=select(lambda c: c[0] == 1),
        numeric_body_and_totals=select(lambda c: c[0] >= 2 and c[1] >= 2),
        complete_district_rows=[
            sum(all(c in actual for c in gold if c[0] == r) for r in range(2, 15)),
            13,
        ],
        exact_entire_table=(actual == gold and shape == labels["shape"]),
        missing_or_changed=list((gold - actual).elements()),
        extra_or_changed=list((actual - gold).elements()),
    )


def aggregate(binary):
    path = Path(f"{binary}-output/p38.layout.json")
    scored = assess(path)
    # Preserve the exact historical full-score payload hash for this layout.
    receipt = hashlib.sha256((json.dumps(scored, indent=2) + "\n").encode()).hexdigest()
    scored.pop("missing_or_changed")
    scored.pop("extra_or_changed")
    scored["private_full_score_sha256"] = receipt
    doc = json.loads(path.read_text())["document"]
    stats = doc["stats"]
    scored["word_audit"] = {k: stats[k] for k in ("words", "unassigned_words", "duplicated_words")}
    # Post-run diagnostic, separate from all prespecified scores. Check for
    # the observed one-row displacement. Preserve all column and span data.
    table = max((t for t in doc["elements"] if t["role"] == "table"), key=overlap, default={})
    observed = Counter(
        (
            c["row"],
            c["col"],
            c.get("rowspan", 1),
            c.get("colspan", 1),
            " ".join(c["text"].split()),
            c.get("header", False),
        )
        for c in table.get("cells", [])
    )
    labels = json.loads(Path("p38.labels.json").read_text())["cells"]
    shifted = Counter((r + 1, c, *rest) for r, c, *rest in labels if r >= 2)
    scored["posthoc_body_and_total_cells_at_row_plus_one"] = [
        sum((observed & shifted).values()),
        sum(shifted.values()),
    ]
    return scored


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prep()
    elif sys.argv[1] == "report":
        report = {binary: aggregate(binary) for binary in ("rootplus", "candidate")}
        print(json.dumps(report, indent=2))
    else:
        raise SystemExit("Use prepare or report")
