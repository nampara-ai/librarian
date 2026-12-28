"""Research review routing on authentic native records. Never assert a safe release.

Input can include sensitive data. Run locally on one verified records JSON.
The policy produces review reasons and aggregate figure counts by table.
"""

import argparse
import json
import math
import statistics
from collections import defaultdict
from pathlib import Path


def center(cell):
    box = cell.get("bbox") or {}
    x, width = box.get("x"), box.get("w")
    if x is None or width is None or width <= 0:
        return None
    position = x + width / 2
    return position if math.isfinite(position) else None


def normalize(text):
    return " ".join(text.casefold().split())


def inspect_table(table):
    """Require independent horizontal support for every numeric body lane."""
    points = defaultdict(list)
    evidence = {}
    stubs = set()
    claims = set()
    reasons = set()
    for row in table["records"]:
        cells = {c["col"]: c for c in row["cells"] if c["text"].strip()}
        if row["role"] == "header":
            evidence.update({(row["row"], col): cell for col, cell in cells.items()})
            continue
        if row["role"] not in {"data", "total"} and not row["figures"]:
            continue
        label = row.get("label_col")
        if row["figures"] and label not in cells:
            reasons.add("missing_label")
        for f in row["figures"]:
            claims.add(f["col"])
            if label is None or label >= f["col"]:
                reasons.add("stub_order")
        for col, cell in cells.items():
            text = cell["text"]
            if label == col or any(c.isalpha() for c in text):
                stubs.add(col)
            elif any(c.isdecimal() for c in text):
                x = center(cell)
                if x is None:
                    reasons.add("body_position")
                else:
                    points[col].append(x)
    if not claims:
        return {"no_projection"}
    if not claims.issubset(points):
        reasons.add("unanchored_figure")
    if not points:
        return reasons
    cols = sorted(points)
    if any(i >= cols[0] for i in stubs):
        reasons.add("interleaved_text")
    centers = [statistics.median(points[c]) for c in cols]
    if any(a >= b for a, b in zip(centers, centers[1:], strict=False)):
        reasons.add("body_order")
    if len(cols) < 2:
        reasons.add("single_lane")
        return reasons
    cuts = [(a + b) / 2 for a, b in zip(centers, centers[1:], strict=False)]
    edges = [2 * centers[0] - cuts[0], *cuts, 2 * centers[-1] - cuts[-1]]
    headers = {c["col"]: c for c in table["columns"]}
    occupied = set()
    paths = set()
    groups = defaultdict(list)
    for i, col in enumerate(cols):
        column = headers.get(col, {})
        anchors = [tuple(a) for a in column.get("header_cells", [])]
        path = tuple(normalize(s) for s in column.get("path", []))
        if not anchors or len(anchors) != len(path) or column.get("inferred_cells"):
            reasons.add("uncertain_header")
            continue
        if anchors[-1] in occupied or path in paths:
            reasons.add("shared_heading")
        paths.add(path)
        occupied.add(anchors[-1])
        for addr, segment in zip(anchors, path, strict=True):
            source = evidence.get(addr, {})
            if not segment or segment != normalize(source.get("text", "")):
                reasons.add("unverified_path")
            groups[addr].append(i)
        leaf = center(evidence.get(anchors[-1], {}))
        if leaf is None or not edges[i] < leaf < edges[i + 1]:
            reasons.add("leaf_outside_lane")
    for addr, members in groups.items():
        x = center(evidence.get(addr, {}))
        a, b = members[0], members[-1]
        if members != list(range(a, b + 1)) or x is None or not edges[a] < x < edges[b + 1]:
            reasons.add("parent_outside_group")
    return reasons


def route(tables):
    warned = {t["page"] for t in tables if t["review"]}
    for table in tables:
        reasons = inspect_table(table)
        if table["page"] in warned:
            reasons.add("page_warning")
        yield {
            "page": table["page"],
            "element": table["element"],
            "figures": sum(len(r["figures"]) for r in table["records"]),
            "hold_reasons": sorted(reasons),
        }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("records", type=Path)
    report = json.loads(parser.parse_args().records.read_bytes())
    print(json.dumps(list(route(report["tables"])), indent=2))
