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


def exposed(page, pg, proof, log):
    """Require the row's own cell fills, followed by visible type and no overpainting."""
    import fitz

    y, z = proof["bounds"]
    boxes = proof["boxes"]
    first = boxes[0][0]
    last = boxes[-1][1]
    matched = set()
    printed = False
    for op, (a, b, c, d) in log:
        if a >= last or c <= first or b >= z - 0.05 or d <= y + 0.05:
            continue
        if op == "fill-text":
            if len(matched) != len(boxes):
                return False
            printed = True
        elif op == "fill-path" and not printed and abs(y - b) < 0.05 and abs(z - d) < 0.05:
            mask = [i for i, (lo, hi) in enumerate(boxes) if min(hi, c) - max(lo, a) > 0.05]
            if not mask:
                continue
            if len(mask) != 1 or mask[0] in matched:
                return False
            x1, x2 = boxes[mask[0]]
            if abs(x1 - a) > 0.05 or abs(x2 - c) > 0.05:
                return False
            matched.add(mask[0])
        else:
            return False
    if not printed:
        return False
    if any(a.rect.intersects(fitz.Rect(first, y, last, z)) for a in page.annots() or []):
        return False
    # A second pass over the actual appearance catches invisible text,
    # blank cells, white-on-white glyphs and clipping. Limit to the row.
    clip = fitz.Rect(first, y, last, z)
    if clip.width * clip.height > 1_000_000:
        return False
    pix = page.get_pixmap(matrix=fitz.Matrix(3, 3), colorspace=fitz.csGRAY, clip=clip)
    gray = pix.samples
    for ids in proof["words"]:
        for i in ids:
            w = pg["words"][i]["bbox"]
            x0 = max(0, int(w["x"] * 3) - pix.x)
            x1 = min(pix.width, int((w["x"] + w["w"]) * 3) - pix.x)
            # A thin dash may fill one raster row. Include its immediate background.
            padding = 2 if w["h"] * 3 < 3 else 0
            y0 = max(0, int(w["y"] * 3) - pix.y - padding)
            y1 = min(pix.height, int((w["y"] + w["h"]) * 3) - pix.y + padding)
            if x1 <= x0 or y1 <= y0:
                return False
            pixels = b"".join(
                gray[j * pix.stride + x0 : j * pix.stride + x1] for j in range(y0, y1)
            )
            if max(pixels) - min(pixels) < 32:
                return False
    return True


def header_ok(pages, meta, row):
    page = pages[meta["header_page"]]
    groups = meta["header_word_ids"]
    paths = meta["columns"]
    if not len(groups) == len(paths) or not all(
        [ledger.reader.bound(page, ids) for ids in group] == path
        for group, path in zip(groups, paths, strict=True)
    ):
        return False
    years, bad = ledger.dates(meta, page)
    if bad or not years or meta["page"] != row["page"]:
        return False
    cells = row["cells"]
    cols = [c["column"] for c in cells]
    return (
        cols == sorted(set(cols))
        and len({c["address"] for c in cells}) == len(cells)
        and all(
            0 <= j < len(years) and years[j] == c["year"] for j, c in zip(cols, cells, strict=True)
        )
    )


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
            log = page.get_bboxlog()
            second = page.get_text("words")
            for i, row in items:
                meta = index["tables"][row["table"]]
                if not header_ok(pages, meta, row):
                    continue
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
                if proof and exposed(page, pg, proof, log):
                    recovered = deepcopy(row)
                    for c in recovered["cells"]:
                        c["review"] = []
                    recovered["painted_cells"] = proof
                    changed[i] = recovered
                    stats["painted_amounts"] += len(row["cells"])
    if not changed:
        return index
    return dict(index, rows=[changed.get(i, r) for i, r in enumerate(index["rows"])])
