"""Compare two parses of private one-table PDFs at fixed cell addresses.

The answer file is a JSON list. Each item has file (a PDF basename), sha256,
rows (a rectangular text matrix) and cells (zero-based row and col, optional
rowspan and colspan, default 1). Only spanning cells need to be listed.
Place text at the upper left of each span and empty strings in covered slots.
Provide header_rows to score body text with its row label and heading path.
Paired row changes require the same unique value in the same column in the
answer and both readings. Links use the supplied header depth. Sign comparisons
require matching positions and matching text after removing whitespace, sign
marks and parentheses. They preserve the exact sign glyphs and their order.
A wrong table count yields no predictions.
Use rows=[] and cells=[] for a negative page. Run with Python 3.12 and blake3.
"""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

from blake3 import blake3


def clean(text):
    return " ".join(text.split())


def spans(cells, shape, *, expected=None):
    occupied = set()
    result = set()
    for cell in cells:
        i, j = cell["row"], cell["col"]
        h, w = cell.get("rowspan", 1), cell.get("colspan", 1)
        if not (0 <= i < i + h <= shape[0] and 0 <= j < j + w <= shape[1]):
            raise ValueError("cell outside declared grid")
        for row in range(i, i + h):
            for col in range(j, j + w):
                if (row, col) in occupied:
                    raise ValueError("overlapping cells")
                if expected is not None and (row, col) != (i, j) and clean(expected[row][col]):
                    raise ValueError("text in a covered position")
                occupied.add((row, col))
        if h * w > 1:
            result.add((i, j, h, w))
    if expected is None and len(occupied) != shape[0] * shape[1]:
        raise ValueError("incomplete parsed grid")
    return result


def links(text, groups, depth):
    """Require the printed stub and full heading path for each body entry."""
    if not depth:
        return set()
    labels = {(r, c): s for r, c, s in text if r < depth or c == 0}
    for i, j, h, w in groups:
        label = labels.get((i, j))
        if label:
            for r in range(i, i + h):
                for c in range(j, j + w):
                    labels[r, c] = label
    result = set()
    for r, c, value in text:
        stub = labels.get((r, 0))
        if r < depth or c == 0 or not stub:
            continue
        path = tuple(labels.get((i, c)) for i in range(depth))
        if any(path):
            result.add((r, c, stub, path, value))
    return result


def unique_rows(cells, depth):
    """Index unique body values within each column for row comparisons."""
    if not depth:
        return {}
    positions = {}
    for row, col, value in cells:
        if col and row >= depth:
            key = col, value
            positions[key] = row if key not in positions else None
    return {key: row for key, row in positions.items() if row is not None}


def marks(cells, depth):
    """Match sign characters at fixed addresses with unchanged magnitude and unit."""
    if not depth:
        return {}
    result = {}
    signs = "+-−–\u2014()"
    for r, c, value in cells:
        if r < depth or not c or not any(ch.isdecimal() for ch in value):
            continue
        token = "".join(value.split())
        if any(not ch.isdecimal() and ch not in signs + "$€£¥₹,.%" for ch in token):
            continue
        body = "".join(ch for ch in token if ch not in signs)
        result[r, c, body] = tuple((i, ch) for i, ch in enumerate(token) if ch in signs)
    return result


def compare_marks(totals, text, old_cells, new_cells, depth):
    expected = marks(text, depth)
    errors = []
    coverage = []
    for side, cells in (("before", old_cells), ("after", new_cells)):
        actual = marks(cells, depth)
        shared = expected.keys() & actual.keys()
        wrong = {k for k in shared if expected[k] != actual[k]}
        coverage.append(shared)
        errors.append(wrong)
        totals[f"comparable_signs_{side}"] += len(shared)
        totals[f"wrong_signs_{side}"] += len(wrong)
    # Separate new coverage from a changed sign on an existing reading.
    paired = coverage[0] & coverage[1]
    totals["paired_signs"] += len(paired)
    totals["sign_repairs"] += len((errors[0] - errors[1]) & paired)
    totals["sign_regressions"] += len((errors[1] - errors[0]) & paired)
    totals["new_wrong_signs"] += len(errors[1] - errors[0])
    totals["removed_wrong_signs"] += len(errors[0] - errors[1])


def reading(path, digest, expected):
    report = json.loads(path.read_bytes())
    doc = report["document"]
    stats = doc["stats"]
    if report["source_blake3"] != digest or stats["pages"] != 1:
        raise ValueError("wrong source or page count")
    if (
        stats["unassigned_words"]
        or stats["duplicated_words"]
        or stats["chars_in"] != stats["chars_out"] + stats["hyphens_removed"]
    ):
        raise ValueError("source accounting failure")
    tables = [e for e in doc["elements"] if e["role"] == "table"]
    observed = set()
    for table in tables:
        size = table["rows"], table["cols"]
        observed = spans(table["cells"], size)
        ids = [w for cell in table["cells"] for w in cell.get("words", [])]
        if len(ids) != len(set(ids)) or sorted(ids) != sorted(table["words"]):
            raise ValueError("table word accounting failure")
    if len(tables) != int(bool(expected)):
        return (
            {"count": False, "shape": False, "topology": False, "exact": False},
            set(),
            set(),
            set(),
        )
    if not expected:
        return {"count": True, "shape": True, "topology": True, "exact": True}, set(), set(), set()
    shape, groups, text, depth = expected
    table = tables[0]
    size = (table["rows"], table["cols"])
    cells = table["cells"]
    actual = {(c["row"], c["col"], clean(c["text"])) for c in cells if clean(c["text"])}
    matching = observed == groups and size == shape
    return (
        {
            "count": True,
            "shape": size == shape,
            "topology": matching,
            "exact": matching and actual == text,
        },
        actual,
        observed,
        links(actual, observed, depth),
    )


def compare(items, pdfs, before, after):
    if not items:
        raise ValueError("empty trial")
    totals = Counter()
    seen = set()
    for item in items:
        name = Path(item["file"])
        if name.name != item["file"] or name.suffix.lower() != ".pdf":
            raise ValueError("expected PDF basename")
        data = (pdfs / name).read_bytes()
        digest = blake3(data).hexdigest()
        if hashlib.sha256(data).hexdigest() != item["sha256"] or digest in seen:
            raise ValueError("source mismatch or duplicate")
        seen.add(digest)
        rows = item["rows"]
        expected = None
        groups = set()
        targets = set()
        text = set()
        depth = 0
        if rows:
            shape = len(rows), len(rows[0])
            if not shape[1] or any(len(r) != shape[1] for r in rows):
                raise ValueError("expected rectangular matrix")
            text = {
                (i, j, clean(s))
                for i, row in enumerate(rows)
                for j, s in enumerate(row)
                if clean(s)
            }
            groups = spans(item["cells"], shape, expected=rows)
            totals["spans"] += len(groups)
            depth = item.get("header_rows", 0)
            if not isinstance(depth, int) or not 0 <= depth <= shape[0]:
                raise ValueError("invalid header depth")
            targets = links(text, groups, depth)
            totals["links"] += len(targets)
            expected = shape, groups, text, depth
            totals["nonblank"] += len(text)
        elif item["cells"]:
            raise ValueError("unexpected cells on a negative page")
        else:
            totals["negatives"] += 1
        totals["pages"] += 1
        path = name.with_suffix(".layout.json")
        left, old_cells, prior, previous = reading(before / path, digest, expected)
        right, new_cells, current, proposed = reading(after / path, digest, expected)
        old, new = text & old_cells, text & new_cells
        compare_marks(totals, text, old_cells, new_cells, depth)

        # A repeated amount cannot identify its source row. Count collisions
        # only for values unique within the same column on both sides.
        reference = unique_rows(text, depth)
        totals["unique_values"] += len(reference)
        prior_rows = unique_rows(old_cells, depth)
        new_rows = unique_rows(new_cells, depth)
        for side, positions in (("before", prior_rows), ("after", new_rows)):
            shared = reference.keys() & positions.keys()
            totals[f"located_{side}"] += len(shared)
            totals[f"wrong_row_{side}"] += sum(positions[k] != reference[k] for k in shared)

        # Hold coverage fixed. Omitting a misplaced entry cannot earn a repair.
        paired = reference.keys() & prior_rows.keys() & new_rows.keys()
        totals["paired_values"] += len(paired)
        totals["row_repairs"] += sum(prior_rows[k] != reference[k] == new_rows[k] for k in paired)
        totals["row_regressions"] += sum(
            prior_rows[k] == reference[k] != new_rows[k] for k in paired
        )

        # A page can gain correct links and introduce other incorrect ones.
        # Keep the absolute counts too. An abstention removes both kinds.
        old_links, new_links = previous & targets, proposed & targets
        totals["wrong_links_before"] += len(previous - targets)
        totals["wrong_links_after"] += len(proposed - targets)
        totals["new_wrong_links"] += len((proposed - previous) - targets)
        totals["removed_wrong_links"] += len((previous - proposed) - targets)
        totals["links_before"] += len(old_links)
        totals["links_after"] += len(new_links)
        totals["link_gains"] += len(new_links - old_links)
        totals["link_losses"] += len(old_links - new_links)
        # Count specific span errors even on pages that fail both exact checks.
        totals["span_gains"] += len((current - prior) & groups)
        totals["span_losses"] += len((prior - current) & groups)
        totals["new_wrong_spans"] += len((current - prior) - groups)
        totals["removed_wrong_spans"] += len((prior - current) - groups)
        if not expected:
            totals["false_tables_before"] += int(not left["count"])
            totals["false_tables_after"] += int(not right["count"])
            totals["new_false_tables"] += int(left["count"] and not right["count"])
            totals["removed_false_tables"] += int(not left["count"] and right["count"])
        for metric in left:
            totals[f"{metric}_before"] += int(left[metric])
            totals[f"{metric}_after"] += int(right[metric])
        totals["exact_gains"] += int(right["exact"] and not left["exact"])
        totals["exact_losses"] += int(left["exact"] and not right["exact"])
        totals["nonblank_before"] += len(old)
        totals["nonblank_after"] += len(new)
        totals["nonblank_gains"] += len(new - old)
        totals["nonblank_losses"] += len(old - new)
    return totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("truth", "pdfs", "before", "after"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    totals = compare(json.loads(args.truth.read_bytes()), args.pdfs, args.before, args.after)
    print(json.dumps(totals, sort_keys=True))


if __name__ == "__main__":
    main()
