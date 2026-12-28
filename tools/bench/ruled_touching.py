"""Audit --touching output against its fixed default review and a private key.

A challenge requests inspection. It never supplies a replacement. Count both
correct proposals challenged and wrong proposals missed across the entire key.
"""

import argparse
import json
import re
from collections import Counter
from itertools import combinations, groupby
from pathlib import Path

from PIL import Image
from ruled_digits import distinct, lookup, page_counts
from ruled_review import aligned, compact, score


def number(text):
    return text and len(text) <= 16 and re.fullmatch(r"[0-9]+(?:[.,][0-9]+)*", text)


def windows(image, ink, spans):
    """Rebuild the run and window boxes using only the recorded pitch and ink."""
    left, top, right, bottom = ink
    h = bottom - top
    if not (
        0 <= left < right <= image.width
        and 0 <= top < bottom <= image.height
        and 10 <= h <= 96
        and right - left <= 12 * h
    ):
        raise ValueError("invalid ink")
    crop = image.crop(ink).convert("RGB")
    cols = {}
    for x in range(left, right):
        for y in range(top, bottom):
            r, g, b = crop.getpixel((x - left, y - top))
            if 2126 * r + 7152 * g + 722 * b < 1550000:
                cols.setdefault(x, []).append(y)

    def box(xs):
        ys = [y for x in xs for y in cols[x]]
        return [xs[0], min(ys), xs[-1] + 1, max(ys) + 1]

    runs = groupby(enumerate(cols), key=lambda v: v[1] - v[0])
    result = []
    end = left
    for (_, group), span in zip(runs, spans, strict=True):
        xs = [x for _, x in group]
        rect = box(xs)
        if rect != span["rect"] or 4 * (rect[0] - end) > 3 * h:
            raise ValueError("incorrect run")
        end = rect[2]
        height = rect[3] - rect[1]
        width = len(xs)
        count = span["slots"]
        if type(count) is not int:
            raise ValueError("invalid slot count")
        if width > height and height >= 9:
            pitch = span.get("pitch")
            if not (
                type(pitch) is int
                and pitch > 0
                and 2 <= count <= 4
                and 3 * abs(width - count * pitch) <= pitch
            ):
                raise ValueError("unsupported width")
        elif count != 1 or "pitch" in span:
            raise ValueError("split ordinary glyph")
        edges = [(j * width + count // 2) // count for j in range(count + 1)]
        result.extend((box(xs[a:b]), count > 1) for a, b in zip(edges[:-1], edges[1:], strict=True))
    if len(result) <= len(spans):
        raise ValueError("no joined run")
    return result


def source(pair, cells, words):
    i, k = pair
    c = lookup(cells, i)
    (j,) = c["words"]
    word = lookup(words, j)
    ch = lookup(word["text"], k)
    if (
        "warning" in c
        or not 0.85 <= word["confidence"] <= 1
        or not number(word["text"])
        or ch not in "0123456789"
    ):
        raise ValueError("unqualified evidence")
    return c, ch


def verify(checks, cells, words, image):
    """Return independent tallies and the set of challenged positions per cell."""
    seen = {}
    counts = Counter()
    for check in checks:
        i = check["cell"]
        c = lookup(cells, i)
        value = c["proposal"]
        if (
            i in seen
            or not number(value)
            or "warning" in c
            or not c["attempted"]
            or [r["text"] for r in c["readings"]] != [value, value]
            or any(not r["covered"] or r["confidence"] < 0.65 for r in c["readings"])
            or set(check) != {"cell", "prior_count_matches", "spans", "glyphs", "conflicts"}
        ):
            raise ValueError("invalid proposal or extra output")
        prior = check["prior_count_matches"]
        if type(prior) is not bool:
            raise ValueError("invalid count comparison")
        pieces = windows(image, c["ink"], check["spans"])
        height = max(b - y for (_, y, _, b), _ in pieces)
        conflicts = {}
        for k, (ch, (rect, joined), glyph) in enumerate(
            zip(value, pieces, check["glyphs"], strict=True)
        ):
            h = rect[3] - rect[1]
            if (
                height < 9
                or (ch.isdigit() and 4 * h < 3 * height)
                or (not ch.isdigit() and 3 * h > 2 * height)
            ):
                raise ValueError("invalid height")
            if glyph is None:
                continue
            if glyph["rect"] != rect or not ch.isdigit():
                raise ValueError("misplaced vote")
            (first, a), (second, b) = [source(p, cells, words) for p in glyph["examples"]]
            if a != b or not all(distinct(m, n) for m, n in combinations((c, first, second), 2)):
                raise ValueError("votes disagree or repeat a row")
            counts["votes"] += 1
            if a != ch:
                conflicts[k] = (a, joined)
                counts["joined_conflicts" if joined else "isolated_conflicts"] += 1
        if [v["position"] for v in check["conflicts"]] != list(conflicts):
            raise ValueError("missing or invented conflict")
        for finding in check["conflicts"]:
            other, ch = source(finding["proposed_example"], cells, words)
            if not distinct(c, other) or lookup(value, finding["position"]) != ch:
                raise ValueError("invalid proposed-digit comparison")
        counts.update(
            checks=1,
            prior_unaligned=int(not prior),
            flags=int(bool(conflicts)),
            flags_prior_unaligned=int(not prior and bool(conflicts)),
        )
        seen[i] = conflicts
    return counts, seen


def audit(keys, images, layouts, control, trial):
    counts = score(keys, images, layouts, control)
    for key in keys:
        path = images / key["file"]
        name = path.stem + ".json"
        baseline = json.loads((control / name).read_bytes())
        result = json.loads((trial / name).read_bytes())
        checks = result.pop("touch_checks")
        if result != baseline:
            raise ValueError("default review changed")
        (page,) = json.loads((layouts / (path.stem + ".layout.json")).read_bytes())["pages"]
        cells = baseline["cells"]
        page_counts(key["cells"], page, cells, baseline["page_matches"], path)
        with Image.open(path) as image:
            stats, seen = verify(checks, cells, page["words"], image)
        counts.update(stats)
        for j, (*area, ref) in enumerate(key["cells"]):
            ids = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
            if len(ids) != 1 or ids[0] not in seen:
                continue
            i = ids[0]
            value = cells[i]["proposal"]
            ref = compact(ref)
            counts["key_checks"] += 1
            if not seen[i]:
                continue
            counts["false_flags" if value == ref else "caught"] += 1
            counts["uncertain_flags"] += j in key.get("low_confidence_indices", [])
            for k, (ch, joined) in seen[i].items():
                right = len(value) == len(ref) and ch == ref[k]
                counts["supported" if right else "unconfirmed"] += 1
                counts["supported_joined"] += right and joined

    counts["missed"] = counts["wrong_suggestions"] - counts["caught"]
    counts["outside"] = counts["flags"] - counts["caught"] - counts["false_flags"]
    for name in ("key_checks", "flags", "caught", "false_flags", "checks", "votes"):
        counts.setdefault(name, 0)
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("key", "images", "layouts", "control", "trial"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    print(
        json.dumps(
            audit(
                json.loads(args.key.read_bytes()),
                args.images,
                args.layouts,
                args.control,
                args.trial,
            ),
            sort_keys=True,
        )
    )
