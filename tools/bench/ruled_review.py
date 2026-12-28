"""Score private hand-transcribed regions of original single-page PNG scans.

Each key entry has file, sha256 and cells. Each cell is [left, top, right,
bottom, text] in source pixels. A blank field has text "". An empty cells list
denotes a negative page. Run after freezing both the reader and answer key.
"""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path

from blake3 import blake3


def center_in(a, b):
    x, y, r, d = a
    return b[0] <= (x + r) / 2 < b[2] and b[1] <= (y + d) / 2 < b[3]


def aligned(a, b):
    if not center_in(a, b) or not center_in(b, a):
        return False
    for i in [0, 1]:
        common = min(a[i + 2], b[i + 2]) - max(a[i], b[i])
        if 2 * common < max(a[i + 2] - a[i], b[i + 2] - b[i]):
            return False
    return True


def compact(s):
    return "".join(s.split())


def page_score(key, layout, review):
    (page,) = layout["pages"]
    sx, sy = review["width"] / page["width"], review["height"] / page["height"]
    words = page["words"]
    cells = review["cells"]
    totals = Counter(
        pages=1,
        annotated=len(key),
        detected=len(cells),
        reread=sum(c["attempted"] for c in cells),
        proposed=sum(c["proposal"] is not None for c in cells),
        controls=int(not key),
        false_pages=int(not key and bool(cells)),
    )
    owned = set()
    for cell in cells:
        for i in cell["words"]:
            if i in owned or not 0 <= i < len(words):
                raise ValueError("invalid or repeated word index")
            owned.add(i)
        if cell["proposal"] is not None:
            readings = cell["readings"]
            if len(readings) != 2 or any(r["text"] != cell["proposal"] for r in readings):
                raise ValueError("proposal lacks two matching reads")

    def pixels(box):
        return (
            sx * box["x"],
            sy * box["y"],
            sx * (box["x"] + box["w"]),
            sy * (box["y"] + box["h"]),
        )

    original = [
        (pixels(c["bbox"]), compact(c["text"]))
        for t in layout["document"]["elements"]
        if t["role"] == "table"
        for c in t["cells"]
        if c["text"]
    ]
    used = set()
    for *area, text in key:
        if not (
            0 <= area[0] < area[2] <= review["width"] and 0 <= area[1] < area[3] <= review["height"]
        ):
            raise ValueError("invalid reference box")
        ref = compact(text)
        totals["nonblank"] += bool(ref)
        base = [s for box, s in original if center_in(box, area)]
        totals["table_text_exact"] += bool(ref) and base == [ref]
        match = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
        if len(match) != 1:
            totals["ambiguous"] += len(match) > 1
            continue
        (i,) = match
        if i in used:
            raise ValueError("two reference boxes describe one detection")
        used.add(i)
        c = cells[i]
        before = compact("".join(words[j]["text"] for j in c["words"]))
        after = compact(c["proposal"]) if c["proposal"] is not None else before
        totals.update(
            located=1,
            located_nonblank=int(bool(ref)),
            selected=int(c["attempted"]),
            suggestions=int(c["proposal"] is not None),
            before_exact=int(bool(ref) and ref == before),
            after_exact=int(bool(ref) and ref == after),
            recovered_missing=int(bool(ref) and not before and ref == after),
            repaired=int(bool(ref) and bool(before) and ref != before and ref == after),
            regressions=int(ref == before and ref != after),
            wrong_suggestions=int(c["proposal"] is not None and ref != after),
            filled_blanks=int(not ref and c["proposal"] is not None),
        )
    return totals


def score(keys, images, layouts, reviews):
    total = Counter()
    seen = set()
    for item in keys:
        filename = item["file"]
        if filename != Path(filename).name or not filename.lower().endswith(".png"):
            raise ValueError("expected a PNG basename")
        path = images / filename
        data = path.read_bytes()
        source = blake3(data).hexdigest()
        layout = json.loads((layouts / (path.stem + ".layout.json")).read_bytes())
        review = json.loads((reviews / (path.stem + ".json")).read_bytes())
        if (
            hashlib.sha256(data).hexdigest() != item["sha256"]
            or source in seen
            or source != layout["source_blake3"]
            or source != review["source_blake3"]
        ):
            raise ValueError("duplicate or mismatched source")
        seen.add(source)
        total.update(page_score(item["cells"], layout, review))
    if not seen:
        raise ValueError("empty trial")
    return total


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("key", "images", "layouts", "reviews"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    print(
        json.dumps(
            score(json.loads(args.key.read_bytes()), args.images, args.layouts, args.reviews),
            sort_keys=True,
        )
    )
