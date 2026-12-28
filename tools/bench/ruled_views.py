"""Compare the mixed sheet and local thresholds on identical ruled crops.

Use frozen layouts, original PNGs and a private key as for ruled_review.
Extra per-field roles in the key are optional, with one role per rectangle.
"""

import argparse
import json
from collections import Counter
from pathlib import Path

from ruled_digits import page_counts, signs
from ruled_review import aligned, compact, score


def geometry(review):
    return [
        {
            k: v
            for k, v in cell.items()
            if k not in ("readings", "proposal")
            # A warning triggered by bare digit agreement can differ by arm.
            and (k, v) != ("warning", "unaccounted_mark")
        }
        for cell in review["cells"]
    ]


def decimal_places(value):
    # Literal periods only. Do not infer a locale or a monetary unit.
    suffix = value.rpartition(".")
    return sum(c.isdigit() for c in suffix[2]) if suffix[1] else None


def compare_page(key, page, image, review):
    cells = review["cells"]
    matches = review["page_matches"]
    audit = page_counts(key["cells"], page, cells, matches, image)
    extra = {m["cell"]: m["text"] for m in matches if "text" in m}
    counts = Counter(
        all_candidates=len(extra) + sum(c["proposal"] is not None for c in cells),
        all_attempts=audit["attempted"],
        expected_ocr_calls=(audit["attempted"] + 63) // 64,
    )
    roles = key.get("roles", ["field"] * len(key["cells"]))
    for (*box, ref), role in zip(key["cells"], roles, strict=True):
        ref = compact(ref)
        counts["fields"] += 1
        counts["nonblank"] += bool(ref)
        counts[f"{role}_fields"] += 1
        hits = [i for i, c in enumerate(cells) if aligned(box, c["rect"])]
        if len(hits) != 1:
            counts["unlocated"] += 1
            continue
        i = hits[0]
        c = cells[i]
        counts[f"{role}_located"] += 1
        if c.get("warning"):
            counts[c["warning"]] += 1
            counts[f"{role}_warned"] += 1
        original = compact("".join(page["words"][j]["text"] for j in c["words"]))
        counts["first_exact"] += bool(ref) and original == ref
        candidate = extra.get(i, c["proposal"])
        final = original if candidate is None else compact(candidate)
        counts["preview_exact"] += bool(ref) and final == ref
        counts["omitted"] += bool(ref) and not final
        if not c["attempted"]:
            continue
        counts["attempted"] += 1
        a, b = (compact(r["text"]) for r in c["readings"])
        for name, text in (("first_view", a), ("second_view", b)):
            counts[name + "_exact"] += bool(ref) and text == ref
            counts[name + "_missing"] += bool(ref) and not text
        if a == b and a:
            counts["pair_right" if a == ref else "pair_wrong"] += 1
            if a != original:
                counts["changed_pair_right" if a == ref else "changed_pair_wrong"] += 1
        if candidate is None:
            continue
        if c.get("warning") or not final or a != final or b != final or final == original:
            raise ValueError("candidate lacks an unblocked changed agreement")
        counts["candidates"] += 1
        counts["useful" if final == ref else "wrong"] += 1
        counts[f"{role}_candidates"] += 1
        counts["digit_candidates"] += i in extra
        counts["false_fills"] += not ref
        counts["damaged"] += bool(ref) and ref == original
        counts["sign_errors"] += signs(final) != signs(ref)
        counts["sign_losses"] += bool(signs(ref)) and not signs(final)
        counts["decimal_errors"] += decimal_places(final) != decimal_places(ref)
    if (
        counts["preview_exact"] != audit["preview_exact"]
        or counts["preview_exact"] != counts["first_exact"] + counts["useful"] - counts["damaged"]
    ):
        raise ValueError("direct preview and candidate totals disagree")
    return counts


def shared_candidates(key, mixed, isolated):
    """Intersect actual offers from both arms before consulting marked regions."""

    def offers(review):
        result = {
            i: c["proposal"] for i, c in enumerate(review["cells"]) if c["proposal"] is not None
        }
        result.update((m["cell"], m["text"]) for m in review["page_matches"] if "text" in m)
        return result

    original, check = offers(mixed), offers(isolated)
    shared = {i: s for i, s in original.items() if check.get(i) == s}
    attempts = sum(c["attempted"] for c in mixed["cells"])
    counts = Counter(
        pages_to_recheck=int(bool(original)),
        extra_calls_if_rechecked=(attempts + 63) // 64 if original else 0,
        all_shared=len(shared),
        all_mixed=len(original),
    )
    for *area, ref in key["cells"]:
        hits = [i for i, c in enumerate(mixed["cells"]) if aligned(area, c["rect"])]
        if len(hits) != 1 or hits[0] not in original:
            continue
        i = hits[0]
        outcome = "useful" if compact(original[i]) == compact(ref) else "wrong"
        counts[("shared_" if i in shared else "withheld_") + outcome] += 1
    return counts


def compare(keys, images, layouts, mixed, local, isolated=None):
    # Both runs must own each word once and have unique source/key matches.
    roots = {"mixed": mixed, "local": local}
    if isolated is not None:
        roots["isolated"] = isolated
    for root in roots.values():
        score(keys, images, layouts, root)
    result = {k: Counter() for k in roots}
    shared = Counter()
    for key in keys:
        stem = Path(key["file"]).stem
        docs = [json.loads((root / (stem + ".json")).read_bytes()) for root in roots.values()]
        for mode, doc in zip(roots, docs, strict=True):
            if doc.get("local_thresholds") is not (None if mode == "mixed" else True) or doc.get(
                "isolated_tiff"
            ) is not (True if mode == "isolated" else None):
                raise ValueError(f"wrong review for {mode}")
            if geometry(docs[0]) != geometry(doc) or any(
                docs[0][k] != doc[k] for k in ("width", "height", "source_blake3")
            ):
                raise ValueError("crop selection, positions or pixel warnings changed")
        (page,) = json.loads((layouts / (stem + ".layout.json")).read_bytes())["pages"]
        for mode, doc in zip(result, docs, strict=True):
            result[mode].update(compare_page(key, page, images / key["file"], doc))
        if isolated is not None:
            shared.update(shared_candidates(key, docs[0], docs[2]))
    if isolated is not None:
        result["intersection"] = shared
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("key", "images", "layouts", "mixed", "local"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--isolated", type=Path)
    args = parser.parse_args()
    print(
        json.dumps(
            compare(
                json.loads(args.key.read_bytes()),
                args.images,
                args.layouts,
                args.mixed,
                args.local,
                args.isolated,
            ),
            sort_keys=True,
        )
    )
