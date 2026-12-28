"""Audit --window-study evidence against a fixed review and a private key.

Resolve positions from original words before consulting references. Count
complete errors at every length and score positions only at equal length.
"""

import argparse
import json
import re
from collections import defaultdict
from itertools import combinations, islice
from pathlib import Path

from PIL import Image
from ruled_digits import distinct, lookup
from ruled_review import aligned, compact, score
from ruled_touching import number, windows

NUMERIC = re.compile(r"[0-9]+(?:[.,][0-9]+)*")


def check_boxes(cell, boxes):
    left, top, right, bottom = cell["ink"]
    for x, y, r, b in boxes:
        if not all(type(n) is int for n in (x, y, r, b)) or not (
            left <= x < r <= right and top <= y < b <= bottom
        ):
            raise ValueError("glyph outside ink or out of order")
        left = r


def sources(entries, cells, words):
    labels = {}
    samples = defaultdict(list)
    for entry in entries:
        i, boxes = entry["cell"], entry["rects"]
        cell = lookup(cells, i)
        (j,) = cell["words"]
        word = lookup(words, j)
        text = word["text"]
        if (
            set(entry) != {"cell", "rects"}
            or i in labels
            or "warning" in cell
            or not 0.85 <= word["confidence"] <= 1
            or not number(text)
            or len(boxes) != len(text)
        ):
            raise ValueError("invalid source")
        check_boxes(cell, boxes)
        body = max(b - y for _, y, _, b in boxes)
        for ch, (x, y, r, b) in zip(text, boxes, strict=True):
            h = b - y
            if body < 9 or (4 * h < 3 * body if ch.isdigit() else 5 * h > 3 * body):
                raise ValueError("invalid source height")
            if ch.isdigit():
                samples[ch].append((cell, h, r - x))
        labels[i] = text
    return labels, samples


def pitch(samples, target, height):
    widths = []
    classes = 0
    for group in samples.values():
        peers = (s for s in group if distinct(target, s[0]))
        before = len(widths)
        widths.extend(w for _, h, w in islice(peers, 128) if 5 * abs(h - height) <= height)
        classes += len(widths) > before
    if classes < 8:
        raise ValueError("insufficient pitch sources")
    return sorted(widths)[len(widths) // 2]


def resolve(glyphs, target, cells, labels):
    if not 1 <= len(glyphs) <= 16:
        raise ValueError("invalid position count")
    check_boxes(target, (g["rect"] for g in glyphs if g is not None))
    result = []
    for glyph in glyphs:
        if glyph is None:
            result.append(None)
            continue
        if set(glyph) != {"rect", "examples"}:
            raise ValueError("extra glyph output")
        (a, k), (b, j) = glyph["examples"]
        rows = (target, lookup(cells, a), lookup(cells, b))
        if (
            a not in labels
            or b not in labels
            or not all(distinct(x, y) for x, y in combinations(rows, 2))
        ):
            raise ValueError("missing source or reused row")
        ch = lookup(labels[a], k)
        if ch != lookup(labels[b], j):
            raise ValueError("source labels disagree")
        result.append(ch)
    return tuple(result)


def verify(study, cells, words, image):
    labels, samples = sources(study["sources"], cells, words)
    skipped = study["skipped"]
    if (
        set(study) != {"sources", "pairs", "skipped"}
        or type(skipped) is not int
        or skipped < 0
        or len(study["pairs"]) > 1024
        or (skipped and len(study["pairs"]) != 1024)
    ):
        raise ValueError("invalid study or skip count")
    pairs = {}
    for pair in study["pairs"]:
        i = pair["cell"]
        target = lookup(cells, i)
        if i in pairs or "warning" in target or set(pair) != {"cell", "spans", "cuts", "windows"}:
            raise ValueError("invalid window pair")
        pieces = windows(image, target["ink"], pair["spans"])
        for span in pair["spans"]:
            if set(span) - {"rect", "slots", "pitch"}:
                raise ValueError("extra span output")
            _, y, _, b = span["rect"]
            if span["slots"] > 1 and span["pitch"] != pitch(samples, target, b - y):
                raise ValueError("pitch disagrees with sources")
        if max(rect[3] - rect[1] for rect, _ in pieces) < 9:
            raise ValueError("short windows")
        for (rect, _), glyph in zip(pieces, pair["windows"], strict=True):
            if glyph is not None and glyph["rect"] != rect:
                raise ValueError("misplaced window vote")
        cuts = pair["cuts"]
        pairs[i] = (
            None if cuts is None else resolve(cuts, target, cells, labels),
            resolve(pair["windows"], target, cells, labels),
        )
    return pairs


def union(cuts, votes):
    """Supplement abstentions only when every shared position agrees."""
    if cuts is None:
        return votes
    if len(cuts) != len(votes) or any(a and b and a != b for a, b in zip(cuts, votes, strict=True)):
        return cuts
    return tuple(a or b for a, b in zip(cuts, votes, strict=True))


def compare(counts, ref, cuts, votes, uncertain):
    merged = union(cuts, votes)
    numeric = NUMERIC.fullmatch(ref)
    counts.update(key_pairs=1, cuts_absent=int(cuts is None), uncertain_pairs=int(uncertain))
    if numeric:
        counts.update(numeric_pairs=1, paired_digits=sum(ch.isdigit() for ch in ref))
    for name, arm in (("cuts", cuts), ("windows", votes), ("union", merged)):
        if arm is None:
            continue
        known = len(arm) - arm.count(None)
        if not numeric:
            kind = "blank" if not ref else "dash" if not ref.strip("-−\u2013\u2014") else "other"
            counts[f"{name}_{kind}_fills"] += known > 0
            continue
        complete = known == len(arm)
        exact = arm == tuple(ref)
        counts[f"{name}_exact"] += exact
        counts[f"{name}_full_wrong"] += complete and not exact
        counts[f"{name}_length_mismatch"] += len(arm) != len(ref)
        if name == "union" and merged != cuts:
            counts["extra_full"] += exact
            counts["extra_bad_full"] += complete and not exact
        if len(arm) != len(ref):
            counts[f"{name}_unaligned_votes"] += known
            if name == "union":
                counts["unaligned_additions"] += known - (
                    len(cuts) - cuts.count(None) if cuts else 0
                )
            continue
        for k, (expected, actual) in enumerate(zip(ref, arm, strict=True)):
            if actual is None:
                continue
            kind = "digit" if expected.isdigit() else "mark"
            outcome = "right" if expected == actual else "wrong"
            counts[f"{name}_{kind}_{outcome}"] += 1
            counts[f"{name}_uncertain_positions"] += uncertain
            if name == "union" and (cuts is None or cuts[k] is None):
                counts[f"added_{kind}_{outcome}"] += 1
                counts["uncertain_additions"] += uncertain


def audit(keys, images, layouts, control, trial):
    counts = score(keys, images, layouts, control)
    for key in keys:
        path = images / key["file"]
        name = path.stem + ".json"
        baseline = json.loads((control / name).read_bytes())
        result = json.loads((trial / name).read_bytes())
        study = result.pop("window_study")
        if result != baseline:
            raise ValueError("default review changed")
        (page,) = json.loads((layouts / (path.stem + ".layout.json")).read_bytes())["pages"]
        cells = baseline["cells"]
        with Image.open(path) as image:
            pairs = verify(study, cells, page["words"], image)
        counts.update(sources=len(study["sources"]), pairs=len(pairs), skipped=study["skipped"])
        for j, (*area, text) in enumerate(key["cells"]):
            ids = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
            ref = compact(text)
            if NUMERIC.fullmatch(ref):
                counts.update(
                    numeric=1,
                    numeric_digits=sum(c.isdigit() for c in ref),
                    numeric_located=int(len(ids) == 1),
                )
            if len(ids) == 1 and ids[0] in pairs:
                compare(
                    counts,
                    ref,
                    *pairs[ids[0]],
                    j in key.get("low_confidence_indices", []),
                )
    counts["outside"] = counts["pairs"] - counts["key_pairs"]
    # Keep zero-error and zero-coverage trials explicit in the JSON report.
    for name in (
        "key_pairs numeric_pairs paired_digits cuts_absent uncertain_pairs "
        "extra_full extra_bad_full unaligned_additions uncertain_additions"
    ).split():
        counts.setdefault(name, 0)
    for arm in ("cuts", "windows", "union", "added"):
        for metric in ("digit_right", "digit_wrong", "mark_right", "mark_wrong"):
            counts.setdefault(f"{arm}_{metric}", 0)
    for arm in ("cuts", "windows", "union"):
        for metric in (
            "exact full_wrong length_mismatch unaligned_votes uncertain_positions "
            "blank_fills dash_fills other_fills"
        ).split():
            counts.setdefault(f"{arm}_{metric}", 0)
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("key", "images", "layouts", "control", "trial"):
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    report = audit(
        json.loads(args.key.read_bytes()), args.images, args.layouts, args.control, args.trial
    )
    print(json.dumps(report, sort_keys=True))
