"""Audit page-local character evidence against a fixed ruled review.

Pass a private key, PNGs, first-pass layouts, original reviews and new
reviews. Keep all references out of both reader runs. See BRUNEL_DIGITS.md.
"""

import argparse
import json
import re
from collections import Counter
from functools import lru_cache
from itertools import combinations
from pathlib import Path

from PIL import Image
from ruled_review import aligned, compact, score


def distinct(a, b):
    return (a["group"], a["row"]) != (b["group"], b["row"]) and (
        a["rect"][3] <= b["rect"][1] or b["rect"][3] <= a["rect"][1]
    )


def lookup(seq, index):
    if type(index) is not int or not 0 <= index < len(seq):
        raise ValueError("invalid evidence index")
    return seq[index]


def separators(value):
    digits = 0
    result = []
    for c in reversed(value):
        if c.isdigit():
            digits += 1
        elif c in ".,":
            result.append((digits, c))
    return result


def signs(value):
    return "".join(c for c in value if c in "+-−\u2013\u2014()")


def enough_column_support(cell, text, cells, words):
    if not separators(text) and sum(c.isdigit() for c in text) < 4:
        return True
    pattern = separators(text)
    matching = 0
    for other in cells:
        if (
            other["group"] != cell["group"]
            or other["col"] != cell["col"]
            or other["row"] == cell["row"]
        ):
            continue
        peers = [words[j] for j in other["words"]]
        value = "".join(w["text"] for w in peers)
        if not all(w["confidence"] >= 0.80 for w in peers):
            continue
        if value.startswith("(") and value.endswith(")"):
            value = value[1:-1]
        elif value.startswith(("+", "-", "−")):
            value = value[1:]
        value = value[1:] if value.startswith(("$", "£", "€")) else value.removesuffix("%")
        if not re.fullmatch(r"[0-9]+(?:[.,][0-9]+)*", value):
            continue
        if value.isdigit() and len(value) < 4:
            continue
        if separators(value) != pattern:
            return False
        matching += "warning" not in other
    return matching >= 3


def boundary(cell, leading, words, source):
    image, scale = source()
    left, top, right, bottom = cell["rect"]
    edge = max(0, left - 3) if leading else right + 2
    box = words[cell["words"][0 if leading else -1]]["bbox"]
    if not box["x"] * scale <= edge <= (box["x"] + box["w"]) * scale:
        return False
    pad = (bottom - top) // 3
    ys = range(max(0, top - pad), min(image.height, bottom + pad))
    for x in range(max(0, edge - 1), min(image.width, edge + 2)):
        dark = 0
        for y in ys:
            r, g, b = image.getpixel((x, y))
            dark += 2126 * r + 7152 * g + 722 * b < 1550000
        if 10 * dark >= 9 * len(ys):
            return True
    return False


def check_release(cell, text, old, cells, words, source):
    if not old:
        if not enough_column_support(cell, text, cells, words):
            raise ValueError("missing column support")
        return
    for mark in "|{}[]":
        if old in (mark + text, text + mark):
            if not boundary(cell, old.startswith(mark), words, source):
                raise ValueError("missing physical rule evidence")
            return
    if (
        len(old) > 16
        or not re.fullmatch(r"[0-9]+(?:[.,][0-9]+)*", old)
        or separators(old) != separators(text)
        or (separators(old) and len(old) != len(text))
        or all(words[j]["confidence"] >= 0.80 for j in cell["words"])
    ):
        raise ValueError("original transcription still blocks this change")


def verify(matches, cells, words, source):
    """Check provenance before scoring, including matches outside labeled areas."""
    accepted = {}
    for entry in matches:
        i = entry["cell"]
        c = lookup(cells, i)
        held = entry.get("held")
        if held is not None and (
            held not in {"column", "original", "confidence", "incomplete"} or "text" in entry
        ):
            raise ValueError("held evidence must have a known reason and no replacement text")
        text = c["readings"][0]["text"] if held else entry["text"]
        old = "".join(words[j]["text"] for j in c["words"])
        if (
            i in accepted
            or not c["attempted"]
            or "warning" in c
            or c["proposal"] is not None
            or len(text) > 16
            or not re.fullmatch(r"[0-9]+(?:[.,][0-9]+)*", text)
            or [r["text"] for r in c["readings"]] != [text, text]
            or max(r["confidence"] for r in c["readings"]) < 0.65
            or text == old
            or any(x in old for x in "+-−–\u2014()$£€%")
        ):
            raise ValueError("match is not a withheld agreement")
        if not held:
            check_release(c, text, old, cells, words, source)
        left, top, right, bottom = c["ink"]
        supported = 0
        for ch, piece in zip(text, entry["glyphs"], strict=True):
            if piece is None:
                if not held:
                    raise ValueError("incomplete evidence cannot carry a reading")
                continue
            supported += ch.isdigit()
            x, y, r, b = piece["rect"]
            if not (left <= x < r <= right and top <= y < b <= bottom):
                raise ValueError("glyph outside crop or out of order")
            left = r
            sources = [c]
            for source_id, offset in piece["examples"]:
                ref = lookup(cells, source_id)
                (j,) = ref["words"]
                word = words[j]
                if (
                    "warning" in ref
                    or word["confidence"] < 0.85
                    or len(word["text"]) > 16
                    or not re.fullmatch(r"[0-9]+(?:[.,][0-9]+)*", word["text"])
                    or lookup(word["text"], offset) != ch
                ):
                    raise ValueError("missing original character evidence")
                sources.append(ref)
            if len(sources) != 3 or not all(distinct(a, b) for a, b in combinations(sources, 2)):
                raise ValueError("reused source row")
        if None in entry["glyphs"] and (supported < 2 or 2 * supported < len(text)):
            raise ValueError("insufficient support for a partial trace")
        if held == "incomplete" and None not in entry["glyphs"]:
            raise ValueError("incomplete reason on a complete trace")
        accepted[i] = entry
    return accepted


def page_counts(key, page, cells, matches, image, *, original=None, prior_matches=None):
    @lru_cache(maxsize=1)
    def source():
        with Image.open(image) as png:
            return png.convert("RGB"), png.width / page["width"]

    words = page["words"]
    if original is None:
        original = cells
    accepted = verify(matches, cells, words, source)
    counts = Counter(
        page_matches=sum("text" in v for v in matches),
        held_traces=sum("held" in v for v in matches),
        control_matches=int(not key and bool(matches)),
    )
    previous = {}
    removed, added = set(), set()
    if prior_matches is not None:
        previous = verify(prior_matches, original, words, source)
        before = {i for i, v in previous.items() if "text" in v}
        after = {i for i, v in accepted.items() if "text" in v}
        removed, added = before - after, after - before
        counts.update(withdrawn_digits=len(removed), added_digits=len(added))

    # Empty crop reads disappear from the agreement denominator. Account
    # for both views on the full page, including unmarked fields.
    for old, cell in zip(original, cells, strict=True):
        expected = old
        if "warning" in cell:
            warning = cell["warning"]
            if warning == "unaccounted_mark":
                texts = [r["text"] for r in cell["readings"]]
                first = "".join(words[j]["text"] for j in cell["words"])
                if not (
                    first.isdigit()
                    or len(texts) == 2
                    and texts[0] == texts[1]
                    and texts[0].isdigit()
                ):
                    raise ValueError("missing unpunctuated reading")
            if warning not in {"raised_digit", "faint_mark", "unaccounted_mark"}:
                raise ValueError("unknown cell warning")
            expected = dict(old, warning=warning, proposal=None)
            counts[warning] += 1
        elif (
            old["proposal"] is not None
            and not old["words"]
            and enough_column_support(old, old["proposal"], original, words)
            and not enough_column_support(cell, old["proposal"], cells, words)
        ):
            # A different cell can lose its vote for this missing amount.
            expected = dict(old, proposal=None)
            counts["lost_column_support"] += 1
        if (
            cell["proposal"] is not None
            and not cell["words"]
            and not enough_column_support(cell, cell["proposal"], cells, words)
        ):
            raise ValueError("missing column support for proposal")
        counts["withdrawn_proposals"] += old["proposal"] is not None and cell["proposal"] is None
        if cell != expected:
            raise ValueError("original cell changed")
        if cell["attempted"]:
            gray, binary = (r["text"] for r in cell["readings"])
            counts["attempted"] += 1
            counts["gray_nonempty"] += bool(gray)
            counts["binary_nonempty"] += bool(binary)
            counts["nonempty_pairs"] += bool(gray and binary)
    for *area, value in key:
        hits = [i for i, c in enumerate(cells) if aligned(area, c["rect"])]
        if len(hits) != 1:
            continue
        (i,) = hits
        cell = cells[i]
        ref = compact(value)
        first = compact("".join(words[j]["text"] for j in cell["words"]))
        old = original[i]["proposal"]
        prior = compact(old) if old is not None else first
        candidate = accepted.get(i, {}).get("text", cell["proposal"])
        final = compact(candidate) if candidate is not None else first
        previous_text = compact(previous.get(i, {}).get("text", prior))
        counts["prior_preview_exact"] += bool(ref) and previous_text == ref
        counts["original_exact"] += bool(ref) and prior == ref
        counts["preview_exact"] += bool(ref) and final == ref
        if candidate is not None:
            counts["preview_sign_changes"] += signs(ref) != signs(final)
            counts["preview_sign_losses"] += bool(signs(ref)) and not signs(final)
        if old is not None and cell["proposal"] is None:
            counts["withdrawn_right" if prior == ref else "withdrawn_wrong"] += 1
            counts["withdrawn_exact_lost"] += bool(ref) and prior == ref != first
            counts["withdrawn_exact_restored"] += bool(ref) and first == ref != prior

        # Preserve the original denominator for withheld pairs, including
        # when a subsequent warning removed an earlier proposal.
        if not cell["attempted"] or old is not None:
            continue
        a, b = (compact(r["text"]) for r in cell["readings"])
        if not a or a != b or a == first:
            continue
        counts["withheld_right" if a == ref else "withheld_wrong"] += 1
        if i in removed or i in added:
            prefix = "withdrawn_digit" if i in removed else "added_digit"
            counts[prefix + ("_right" if a == ref else "_wrong")] += 1
        if i not in accepted:
            continue
        entry = accepted[i]
        if "held" in entry:
            counts["held_" + entry["held"]] += 1
            prefix = "partial" if None in entry["glyphs"] else "full_held"
            counts[prefix + ("_right" if a == ref else "_wrong")] += 1
            continue
        counts["marked_matches"] += 1
        counts["right" if a == ref else "wrong"] += 1
        counts["previously_empty"] += not first and a == ref
        counts["regressed"] += first == ref
        counts["regressed_nonblank"] += bool(ref) and first == ref
        counts["filled_blank"] += not ref
        counts["signed_changes"] += signs(first) != signs(a)
        counts["sign_changes"] += signs(ref) != signs(a)
        counts["sign_losses"] += bool(signs(ref)) and not signs(a)
    counts["pages_above_original"] = int(counts["preview_exact"] > counts["original_exact"])
    counts["pages_with_gain"] = int(counts["preview_exact"] > counts["prior_preview_exact"])
    return counts


def audit(keys, images, layouts, original, reviews):
    # The original scorer checks source identity, rectangles and unique word ownership.
    baseline = score(keys, images, layouts, original)
    totals = Counter()
    for item in keys:
        stem = Path(item["file"]).stem
        old = json.loads((original / (stem + ".json")).read_bytes())
        new = json.loads((reviews / (stem + ".json")).read_bytes())
        original_cells = old.pop("cells")
        cells = new.pop("cells")
        prior_matches = old.pop("page_matches", None)
        matches = new.pop("page_matches")
        if new != old:
            raise ValueError("original review changed")
        (page,) = json.loads((layouts / (stem + ".layout.json")).read_bytes())["pages"]
        totals.update(
            page_counts(
                item["cells"],
                page,
                cells,
                matches,
                images / item["file"],
                original=original_cells,
                prior_matches=prior_matches,
            )
        )
    # Verify the directly scored preview with independent baseline arithmetic.
    expected = (
        baseline["after_exact"]
        + totals["right"]
        - totals["regressed_nonblank"]
        + totals["withdrawn_exact_restored"]
        - totals["withdrawn_exact_lost"]
    )
    if totals["original_exact"] != baseline["after_exact"] or totals["preview_exact"] != expected:
        raise ValueError("preview counts disagree with original review")
    totals.setdefault("prior_preview_exact", 0)
    totals["preview_delta"] = totals["preview_exact"] - totals["prior_preview_exact"]
    totals.setdefault("original_exact", 0)
    totals.setdefault("preview_exact", 0)
    for name in ("pages", "controls", "annotated", "nonblank", "located", "selected"):
        totals[name] = baseline[name]
    return totals


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("key", "images", "layouts", "original", "reviews"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    report = audit(
        json.loads(args.key.read_bytes()),
        args.images,
        args.layouts,
        args.original,
        args.reviews,
    )
    print(json.dumps(report, sort_keys=True))
