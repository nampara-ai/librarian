"""Score --grouped against the unchanged default review from the same reader.

A key supplies image identities and hand-marked cells. Agreement and
source-row checks apply to all candidates before any label is consulted.
"""

import argparse
import json
import re
from itertools import combinations, groupby
from pathlib import Path

from PIL import Image
from ruled_digits import distinct, lookup, page_counts, signs
from ruled_review import aligned, compact, score


def integer(value):
    return re.fullmatch(r"[1-9][0-9]{0,2}(?:,[0-9]{3}){1,3}", value) is not None


def printed(image, ink, value):
    """Reconstruct all groups from source columns, independent of recorded boxes."""
    left, t, r, b = ink
    h = b - t
    if not (
        0 <= left < r <= image.width
        and 0 <= t < b <= image.height
        and 8 <= h <= 128
        and r - left <= 12 * h
    ):
        raise ValueError("invalid ink")
    crop = image.crop(ink).convert("RGB")
    columns = {}
    for x in range(left, r):
        for y in range(t, b):
            red, green, blue = crop.getpixel((x - left, y - t))
            if 2126 * red + 7152 * green + 722 * blue < 1550000:
                columns.setdefault(x, []).append(y)
    pieces, commas = [], []
    edge = left
    for _, run in groupby(enumerate(columns), key=lambda p: p[1] - p[0]):
        xs = [x for _, x in run]
        ys = [y for x in xs for y in columns[x]]
        x, y, u, v = xs[0], min(ys), xs[-1] + 1, max(ys) + 1
        if 2 * (x - edge) > h:
            raise ValueError("wide gap")
        edge = u
        if 2 * (v - y) < h:
            if (
                len(pieces) != len(commas) + 1
                or len(ys) < 2
                or 2 * (y - t) < h
                or 4 * (b - v) > h
                or v - y <= u - x
            ):
                raise ValueError("unexpected mark")
            commas.append([x, y, u, v])
        elif len(pieces) == len(commas):
            pieces.append([x, y, u, v])
        else:
            start, top, _, end = pieces[-1]
            pieces[-1] = [start, min(top, y), u, max(end, v)]
    if len(commas) != value.count(",") or len(pieces) != len(commas) + 1:
        raise ValueError("missing separator or run")
    for i, mark in enumerate(commas):
        if mark[3] <= max(pieces[i][3], pieces[i + 1][3]):
            raise ValueError("mark has no descender")
    span = pieces[-1][2] - pieces[-1][0]
    if not h <= span <= 3 * h or any(
        3 * (v - y) < 2 * h or 2 * abs(3 * (u - x) - span * len(part)) > span
        for (x, y, u, v), part in zip(pieces, value.split(","), strict=True)
    ):
        raise ValueError("inconsistent digit widths or heights")
    return pieces, commas


def crosses(image, page, ink):
    left, t, r, b = ink
    sx = image.width / page["width"]
    sy = image.height / page["height"]
    mid = (t + b) / 2
    for w in page["words"]:
        box = w["bbox"]
        if (
            box["x"] * sx < r
            and (box["x"] + box["w"]) * sx > left
            and box["y"] * sy <= mid <= (box["y"] + box["h"]) * sy
            and any(ch.isnumeric() or ch in "+-−–\u2014(),.$£€%" for ch in w["text"])
        ):
            return True
    return False


def verify(checks, cells, matches, page, image):
    words = page["words"]
    prior = {m["cell"] for m in matches if "text" in m}
    verified = {}
    runs = 0
    for check in checks:
        i = check["cell"]
        c = lookup(cells, i)
        a, b = c["readings"]
        value = a["text"]
        if (
            i in verified
            or i in prior
            or not c["attempted"]
            or c["words"]
            or "warning" in c
            or c["proposal"] is not None
            or not integer(value)
            or value != b["text"]
            or not (a["covered"] or b["covered"])
            or not all(0.65 <= read["confidence"] <= 1 for read in (a, b))
        ):
            raise ValueError("unqualified grouped reread")
        ink = c["ink"]
        h = ink[3] - ink[1]
        pieces, commas = printed(image, ink, value)
        if (
            pieces != [v["rect"] for v in check["parts"]]
            or commas != check["commas"]
            or crosses(image, page, ink)
        ):
            raise ValueError("conflicting pixel or word evidence")
        peers = [lookup(cells, j) for j in check["peers"]]
        if len(peers) != 3 or not all(distinct(x, y) for x, y in combinations([c, *peers], 2)):
            raise ValueError("reused support row")
        for peer in peers:
            originals = [lookup(words, j) for j in peer["words"]]
            text = "".join(w["text"] for w in originals)
            if (
                peer["group"] != c["group"]
                or peer["col"] != c["col"]
                or "warning" in peer
                or not integer(text)
                or text.count(",") < value.count(",")
                or not all(0.8 <= w["confidence"] <= 1 for w in originals)
            ):
                raise ValueError("invalid column witness")
            box = peer["ink"]
            _, marks = printed(image, box, text)
            if (
                3 * abs(box[2] - ink[2]) > h
                or 3 * abs(box[3] - box[1] - h) > h
                or any(
                    3 * abs(x + u - a - d) > 2 * h
                    for (x, _, u, _), (a, _, d, _) in zip(
                        marks[-len(commas) :], commas, strict=True
                    )
                )
            ):
                raise ValueError("misaligned column witness")
        for peer in cells:
            if (
                peer["group"] != c["group"]
                or peer["col"] != c["col"]
                or peer["row"] == c["row"]
                or not peer["words"]
            ):
                continue
            originals = [lookup(words, j) for j in peer["words"]]
            text = "".join(w["text"] for w in originals)
            numeric = any(c.isnumeric() for c in text)
            if not numeric and any(c.isalpha() for c in text):
                continue
            if any(
                w["confidence"] >= 0.8 and set(w["text"]).intersection("+-−–\u2014().$£€%")
                for w in originals
            ):
                raise ValueError("conflicting mark in column")
            if not all(w["confidence"] >= 0.8 for w in originals):
                continue
            if not numeric or integer(text) or re.fullmatch("[0-9]{1,3}", text):
                continue
            raise ValueError("contradictory column")
        parts = check["parts"]
        runs += len(parts)
        valid = True
        for digits, part in zip(value.split(","), parts, strict=True):
            first, second = part["readings"]
            valid &= all(
                r["text"] == digits and r["covered"] and 0.65 <= r["confidence"] <= 1
                for r in (first, second)
            )
        if runs > 64 or ("text" in check) != valid or (valid and check["text"] != value):
            raise ValueError("unsupported group evidence")
        verified[i] = check.get("text")
    return verified


def audit(keys, images, layouts, control, grouped):
    counts = score(keys, images, layouts, control)
    for key in keys:
        path = images / key["file"]
        name = path.stem + ".json"
        original = json.loads((control / name).read_bytes())
        output = json.loads((grouped / name).read_bytes())
        checks = output.pop("group_checks")
        if output != original:
            raise ValueError("default evidence changed")
        (page,) = json.loads((layouts / (path.stem + ".layout.json")).read_bytes())["pages"]
        cells = original["cells"]
        matches = original["page_matches"]
        evidence = page_counts(key["cells"], page, cells, matches, path)
        counts["default_exact"] += evidence["preview_exact"]
        with Image.open(path) as png:
            verified = verify(checks, cells, matches, page, png)
        counts.update(
            extra_calls=int(bool(checks)),
            all_checks=len(checks),
            all_offers=sum(v is not None for v in verified.values()),
            runs=sum(len(c["parts"]) for c in checks),
        )
        offers = {m["cell"]: m["text"] for m in matches if "text" in m}
        for j, (*area, ref) in enumerate(key["cells"]):
            hits = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
            if len(hits) != 1:
                continue
            i = hits[0]
            ref = compact(ref)
            before = compact("".join(page["words"][w]["text"] for w in cells[i]["words"]))
            original = offers.get(i, cells[i]["proposal"])
            if original is not None and original != ref:
                counts["default_wrong"] += 1
                counts["default_regressions"] += before == ref
                if len(ref) == len(original):
                    errors = [(a, b) for a, b in zip(ref, original, strict=True) if a != b]
                    if len(errors) == 1 and all(v in "0123456789" for v in errors[0]):
                        a, b = errors[0]
                        counts[f"default_{a}_read_as_{b}"] += 1
            counts["checked"] += i in verified
            value = verified.get(i)
            counts["preview_exact"] += bool(ref) and (value or original or before) == ref
            if value is None:
                continue
            counts["useful" if value == ref else "wrong"] += 1
            counts["false_fills"] += not ref
            counts["sign_losses"] += bool(signs(ref))
            counts["period_losses"] += "." in ref
            counts["low_confidence"] += j in key.get("low_confidence_indices", [])
            counts["coverage_block"] += not all(a["covered"] for a in cells[i]["readings"])
    counts["outside"] = counts["all_offers"] - counts["useful"] - counts["wrong"]
    if counts["preview_exact"] != counts["default_exact"] + counts["useful"]:
        raise ValueError("preview totals do not reconcile")
    for field in (
        "useful",
        "wrong",
        "false_fills",
        "default_wrong",
        "default_regressions",
        "preview_exact",
    ):
        counts.setdefault(field, 0)
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("key", "images", "layouts", "control", "grouped"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    print(
        json.dumps(
            audit(
                json.loads(args.key.read_bytes()),
                args.images,
                args.layouts,
                args.control,
                args.grouped,
            ),
            sort_keys=True,
        )
    )
