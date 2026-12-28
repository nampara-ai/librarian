"""Recheck a vertical label offset against independently painted PDF cells."""

from collections import defaultdict
from copy import deepcopy
from itertools import pairwise

from blake3 import blake3
from forensic_receipts import pipeline

ledger = pipeline.ledger
EXPECTED = {"displaced_label", "label_body"}


def eligible(row):
    return bool(row["cells"]) and all(set(c["review"]) == EXPECTED for c in row["cells"])


def rectangles(page):
    """Only opaque rectangular fills. Clip paths and stroked decoration give no support."""
    bands = defaultdict(list)
    for op in page.get_drawings():
        if (
            op["type"] != "f"
            or op.get("fill_opacity") != 1
            or not op.get("fill")
            or len(op["items"]) != 1
            or op["items"][0][0] != "re"
            or op.get("layer")
        ):
            continue
        r = op["rect"]
        if r.width <= 0 or r.height <= 0:
            continue
        bands[(round(r.y0, 2), round(r.y1, 2), tuple(op["fill"]))].append((r.x0, r.x1))
    return [(y, z, sorted(xs)) for (y, z, _), xs in bands.items() if len(xs) >= 3]


def compact(s):
    return "".join(s.split())


def verify(row, paper, rects, second, peers):
    labels = row["label_words"]
    if row["ordinal_words"] or not labels or row["label"].endswith(":"):
        return
    first = paper.which[labels[0]]
    if not first or first + 2 >= len(paper.lines):
        return
    prior, stub, nums, following = paper.lines[first - 1 : first + 3]
    if [w.i for w in stub] != labels or not any(c.isalpha() for c in row["label"]):
        return
    if compact(row["label"]) != compact("".join(w.t for w in stub)):
        return
    cells = row["cells"]
    if any(c["year"] is None or len(c["words"]) != 1 for c in cells):
        return
    if any(not any(w.i in peers for w in line) for line in (prior, following)):
        return
    count = len(nums)
    if (
        not 2 <= count <= 8
        or len(cells) < 2
        or not all(c["column"] < count and c["words"] == [nums[c["column"]].i] for c in cells)
    ):
        return
    values = {c["column"]: c["value"] for c in cells}
    for i, w in enumerate(nums):
        if i not in values:
            if w.t not in pipeline.census.annual.DASH:
                return
        else:
            parsed = pipeline.cash.p.parse(w.t)
            if not parsed or str(parsed[0]) != values[i]:
                return
    allowed = set(labels + [w.i for w in nums])
    if any(paper.words[i].get("origin") != "native" for i in allowed):
        return
    # PDF producers also paint individual inter-column gutters. Omit narrow
    # spacers from the proposed grid. Any text falling there still vetoes it.
    em = min(w.em for w in nums)
    rects = [(a, b, [(left, r) for left, r in boxes if r - left >= em]) for a, b, boxes in rects]
    hits = []
    for y, z, boxes in rects:
        if not (prior[-1].y < y < stub[0].y < nums[0].y < z < following[0].y):
            continue
        if len(boxes) != count + 1 or any(a[1] > b[0] + 0.05 for a, b in pairwise(boxes)):
            continue
        # Require repeated identical divisions elsewhere in the table. A single
        # background stripe or free-standing callout is insufficient.
        matching = [
            (a, b)
            for a, b, other in rects
            if len(other) == len(boxes)
            and all(
                abs(left - u) < 0.1 and abs(r - v) < 0.1
                for (left, r), (u, v) in zip(boxes, other, strict=True)
            )
        ]
        if not any(b <= y for a, b in matching) or not any(a >= z for a, b in matching):
            continue
        if any(a < z and y < b and (a, b) != (y, z) for a, b, _ in rects):
            continue
        if any(
            rule["w"] > 0
            and rule["h"] == 0
            and stub[0].y < rule["y"] < nums[0].y
            and rule["x"] < boxes[-1][1]
            and rule["x"] + rule["w"] > boxes[0][0]
            for rule in paper.page["rules"]
        ):
            continue
        members = [[] for _ in boxes]
        raw = [[] for _ in boxes]

        def slot(x, boxes=boxes):
            slots = [i for i, (left, r) in enumerate(boxes) if left <= x <= r]
            return slots[0] if len(slots) == 1 else None

        for i, w in enumerate(paper.words):
            x, yy, _ = ledger.point(w)
            if y < yy < z:
                m = slot(x)
                if m is None or i not in allowed:
                    return
                members[m].append(i)
        for left, a, r, b, s, *_ in second:
            if y < (a + b) / 2 < z:
                m = slot((left + r) / 2)
                if m is None:
                    return
                raw[m].append((left, s))
        targets = [stub] + [[w] for w in nums]
        if not all(
            set(ids) == {w.i for w in group}
            and compact("".join(v for _, v in sorted(tokens)))
            == compact("".join(w.t for w in group))
            for ids, tokens, group in zip(members, raw, targets, strict=True)
        ):
            continue
        hits.append(
            dict(
                bounds=[y, z],
                boxes=boxes,
                words=members,
                prior_reviews=[c["review"] for c in cells],
            )
        )
    return hits[0] if len(hits) == 1 else None


def audit(doc, index, path, stats):
    pending = [(i, r) for i, r in enumerate(index["rows"]) if eligible(r)]
    if not pending or path is None or index["limits"]:
        return index
    import fitz

    payload = path.read_bytes()
    if (
        blake3(payload).hexdigest() != doc["source_blake3"]
        or index["source_blake3"] != doc["source_blake3"]
    ):
        raise ValueError("Unbound PDF")
    stats["vector_documents"] += 1
    pages = {p["number"]: p for p in doc["pages"]}
    bypage = defaultdict(list)
    for i, r in pending:
        bypage[r["page"]].append((i, r))
    changed = {}
    with fitz.open(stream=payload, filetype="pdf") as pdf:
        for n, items in bypage.items():
            page = pdf[n - 1]
            pg = pages[n]
            if (
                page.rotation
                or abs(page.rect.width - pg["width"]) > 0.1
                or abs(page.rect.height - pg["height"]) > 0.1
            ):
                continue
            paper = pipeline.cash.custody.Paper(pg)
            rects = rectangles(page)
            second = page.get_text("words")
            for i, row in items:
                meta = index["tables"][row["table"]]
                width = len(meta["columns"])
                first = paper.which[row["label_words"][0]]
                if (
                    first + 1 >= len(paper.lines)
                    or len(paper.lines[first + 1]) != width
                    or any(
                        ledger.annual(meta["columns"][c["column"]]) != c["year"]
                        for c in row["cells"]
                    )
                ):
                    continue
                peers = {
                    w
                    for r in index["rows"]
                    if r["table"] == row["table"] and r is not row
                    for c in r["cells"]
                    for w in c["words"]
                }
                proof = verify(row, paper, rects, second, peers)
                if proof:
                    recovered = deepcopy(row)
                    for c in recovered["cells"]:
                        c["review"] = []
                    recovered["painted_cells"] = proof
                    changed[i] = recovered
                    stats["painted_amounts"] += len(row["cells"])
    if not changed:
        return index
    return dict(index, rows=[changed.get(i, r) for i, r in enumerate(index["rows"])])
