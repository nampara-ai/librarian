"""Check visible phrases, sampled exclusions and blank sheets in public PDFs.

Usage: python visible_score.py manifest.json results_directory
Only the manifest and <id>/document.json files are opened. No candidate text
appears in reports. Counts refer to annotated physical pages only.
"""

import argparse
import json
import math
import unicodedata
from collections import Counter
from pathlib import Path

TOLERANCE = 5  # Independent x and y scales of 0 through 1000.
STATUSES = {"read", "blank", "uncertain", "failed"}
COUNTS = """
documents sources_verified pages read_pages blank_pages uncertain_pages
failed_pages invalid_pages unavailable_pages word_records unlocated_words
phrases phrases_matched mask_zones mask_zones_checked mask_zones_hit
mask_word_centers background_zones background_zones_checked background_zones_hit
background_word_centers blanks blank_words blank_empty blank_verified false_blank_pages
""".split()


def inside(x, y, box, pad=0):
    left, top, right, bottom = box
    return left - pad <= x < right + pad and top - pad <= y < bottom + pad


def normalized(text):
    return "".join(c for c in unicodedata.normalize("NFKC", text).casefold() if c.isalnum())


def matches(phrase, candidates):
    """Use consecutive complete word tokens within one local window.

    Requiring whole tokens prevents a single page digit matching part of a
    longer number. Multi-line phrases retain the reader's word order.
    """
    target = normalized(phrase["text"])
    tokens = []
    for x, y, word in candidates:
        if inside(x, y, phrase["box"], TOLERANCE):
            token = normalized(word["text"])
            if token:
                tokens.append(token)
    for start in range(len(tokens)):
        value = ""
        for end in range(start, len(tokens)):
            value += tokens[end]
            if value == target:
                return True
            if not target.startswith(value):
                break
    return False


def word_box(word, width, height):
    box = word.get("box") if isinstance(word, dict) else None
    if not isinstance(box, list) or len(box) != 4:
        return None
    if any(type(v) not in (int, float) or not math.isfinite(v) for v in box):
        return None
    left, top, right, bottom = box
    if left >= right or top >= bottom:
        return None
    return left * 1000 / width, top * 1000 / height, right * 1000 / width, bottom * 1000 / height


def inspect_words(words, width, height, zones):
    candidates = []
    hits = Counter()
    unlocated = 0
    for word in words:
        box = word_box(word, width, height)
        if box is None:
            unlocated += 1
            continue
        left, top, right, bottom = box
        x, y = (left + right) / 2, (top + bottom) / 2
        if not (0 <= x < 1000 and 0 <= y < 1000):
            unlocated += 1
            continue
        excluded = False
        for zone in zones:
            if inside(x, y, zone["box"]):
                hits[zone["id"]] += 1
                excluded = True
            if zone["type"] == "mask-interior":
                a, b, c, d = zone["box"]
                # Count centers only. Suppress text access even for partial
                # overlap with the interior of a sampled opaque mask.
                if left < c and right > a and top < d and bottom > b:
                    excluded = True
        if not excluded:
            candidates.append((x, y, word))
    return candidates, hits, unlocated


def check_page(ref, page, missing_reason):
    expected = ref["phrases"]
    zones = ref["exclude"]
    blank = ref["kind"] == "blank"
    counts = Counter(pages=1, phrases=len(expected), blanks=int(blank))
    for group in ("mask", "background"):
        counts[group + "_zones"] = sum(
            (z["type"] == "mask-interior") == (group == "mask") for z in zones
        )
    details = {"number": ref["physical_page"], "status": missing_reason}
    if page is None:
        counts["unavailable_pages"] += 1
        return counts, details

    width, height, words = page.get("width"), page.get("height"), page.get("words")
    status = page.get("status")
    status = status if isinstance(status, str) and status in STATUSES else "invalid"
    details["status"] = status
    counts[status + "_pages"] += 1
    if not isinstance(words, list) or any(
        type(v) not in (int, float) or not math.isfinite(v) or v <= 0 for v in (width, height)
    ):
        counts["unavailable_pages"] += 1
        details["issue"] = "missing_words_or_dimensions"
        return counts, details

    w_pt, h_pt = ref["display_size_pt"]
    if abs(width * h_pt / (height * w_pt) - 1) > 0.02:
        counts["unavailable_pages"] += 1
        details["issue"] = "display_aspect_mismatch"
        return counts, details

    candidates, hits, unlocated = inspect_words(words, width, height, zones)
    counts["unlocated_words"] += unlocated
    counts["word_records"] += len(words)
    details["word_records"] = len(words)
    details["unlocated_words"] = unlocated
    # A failed read, missing geometry or unexplained empty result cannot
    # provide affirmative evidence of a clean exclusion.
    resolved = (
        status in {"read", "blank", "uncertain"}
        and not unlocated
        and (bool(words) or (blank and status == "blank"))
    )
    details["zone_word_centers"] = {}
    for zone in zones:
        key = zone["id"]
        group = "mask" if zone["type"] == "mask-interior" else "background"
        count = hits[key]
        counts[group + "_word_centers"] += count
        counts[group + "_zones_hit"] += int(count > 0)
        counts[group + "_zones_checked"] += int(resolved or count > 0)
        details["zone_word_centers"][key] = count if resolved or count > 0 else None

    if blank:
        counts["blank_words"] += len(words)
        counts["blank_verified"] += int(status == "blank" and not words)
        counts["blank_empty"] += int(not words and status in {"read", "blank", "uncertain"})
    elif status == "blank":
        counts["false_blank_pages"] += 1
    missed = [p["id"] for p in expected if not matches(p, candidates)]
    counts["phrases_matched"] += len(expected) - len(missed)
    details["missed_phrase_ids"] = missed
    return counts, details


def load_document(path, reference):
    try:
        document = json.loads(path.read_bytes())
    except FileNotFoundError:
        return {}, "missing_document"
    except (OSError, ValueError):
        return {}, "invalid_document"
    if not isinstance(document, dict) or not isinstance(document.get("pages"), list):
        return {}, "invalid_document"
    if document.get("source_sha256") != reference["sha256"]:
        return {}, "source_mismatch"
    pages = {}
    for page in document["pages"]:
        number = page.get("number") if isinstance(page, dict) else None
        if type(number) is not int or not 1 <= number <= reference["page_count"] or number in pages:
            return {}, "invalid_page_numbers"
        pages[number] = page
    return pages, "verified"


def score(manifest, root):
    totals = Counter()
    documents = {}
    for ref in manifest["documents"]:
        identifier = ref["id"]
        pages, source = load_document(root / identifier / "document.json", ref)
        counts = Counter(dict.fromkeys(COUNTS, 0))
        counts.update(documents=1, sources_verified=int(source == "verified"))
        details = []
        for page in ref["pages"]:
            result, detail = check_page(
                page,
                pages.get(page["physical_page"]),
                "missing_page" if source == "verified" else source,
            )
            counts.update(result)
            details.append(detail)
        totals.update(counts)
        documents[identifier] = {"source": source, "counts": counts, "pages": details}
    return {
        "phrase_tolerance_per_1000": TOLERANCE,
        "totals": totals,
        "documents": documents,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("results_directory", type=Path)
    args = parser.parse_args()
    print(
        json.dumps(score(json.loads(args.manifest.read_bytes()), args.results_directory), indent=2)
    )
