"""Import a trusted stock layout through its original source digest and page geometry."""

import json
import math


def load_layout(path, source):
    import blake3

    data = json.loads(path.read_text())
    hasher = blake3.blake3()
    with source.open("rb") as f:
        for buf in iter(lambda: f.read(1 << 20), b""):
            hasher.update(buf)
    if data.get("source_blake3") != hasher.hexdigest():
        raise ValueError("Librarian layout belongs to another source")
    if data["document"]["schema"] != "librarian-layout-v2" or data["summary"].get(
        "covered_text_pages"
    ):
        raise ValueError("unsupported or covered-text layout")
    pages = {x["number"]: x for x in data["pages"]}
    if len(pages) != len(data["pages"]):
        raise ValueError("duplicate layout page")
    return pages


def import_page(layout, image):
    sx, sy = image.width / layout["width"], image.height / layout["height"]
    if not (sx > 0 and sy > 0 and math.isclose(sx, sy, rel_tol=0.01)):
        raise ValueError("inconsistent view geometry")
    words = []
    for i, w in enumerate(layout["words"]):
        b = w["bbox"]
        box = [b["x"] * sx, b["y"] * sy, (b["x"] + b["w"]) * sx, (b["y"] + b["h"]) * sy]
        if not (0 <= box[0] < box[2] <= image.width and 0 <= box[1] < box[3] <= image.height):
            raise ValueError("unplaced stock word")
        words.append(
            dict(
                id=i,
                source="librarian",
                text=w["text"],
                box=box,
                origin=w.get("origin"),
                line=w.get("line"),
                confidence=w.get("confidence"),
            )
        )
    return words
