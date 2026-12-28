"""Locate a printed table scale inside the physical annual heading."""

import re
from itertools import pairwise

from forensic_receipts import ownership

ledger = ownership.ledger
SCALE = re.compile(
    r"\(?(?:(?:USD|EUR|GBP|CAD|AUD|JPY|amounts?|dollars?|dollar amounts?|figures)\s+)?in\s+(?:thousand|million|billion|trillion)s?\)?",
    re.I,
)


def unit_line(t, paper):
    # Use the physical extent of this schedule. Restrict to the actual year
    # line and the area above the first figure, excluding free prose.
    if t["page"] != t["header_page"] or not t["rows"]:
        return None
    head = ownership.period(t, paper)
    if not head or len({paper.which[i] for i in head}) != 1:
        return None
    xs = [ledger.point(paper.words[i])[0] for i in head]
    pitch = min(b - a for a, b in pairwise(xs))
    if pitch <= 0:
        return None
    words = {w.i: w for line in paper.lines for w in line}
    labels = [words[i].left for r in t["rows"] for i in r["label_word_ids"] if i in words]
    if not labels:
        return None
    left = min(labels)
    right = xs[-1] + pitch / 2
    header = {i for g in t["header_word_ids"] for ids in g for i in ids}
    body = [paper.which[i] for r in t["rows"] for ids in r["word_ids"] for i in ids]
    if not body or max(paper.which[i] for i in header) >= min(body):
        return None
    marks = []
    # Some producers set an isolated denomination between the column
    # labels and the first account. Search within the schedule boundaries.
    header_lines = {paper.which[i] for i in header}
    first_data = min(body)
    for n in range(min(header_lines), first_data):
        row = [w for w in paper.lines[n] if left <= w.x < right]
        # Multiple declarations in the selected band make a single unit unsafe.
        if not any(ownership.scales(w.t) for w in row):
            continue
        if n not in header_lines:
            raw = ownership.physical.text(row)
            if not all(paper.words[w.i].get("origin") == "native" for w in row) or not (
                SCALE.fullmatch(raw)
                or re.fullmatch(r"\((?:thousands?|millions?|billions?|trillions?)\)", raw, re.I)
            ):
                return None
            marks.append((raw, [w.i for w in row]))
            continue
        if any(
            w.t.casefold().strip(".,()") in {"except", "excluding", "per", "shares", "units"}
            for w in row
        ):
            return None
        if sum(bool(ownership.scales(w.t)) for w in row) != 1:
            return None
        for j, w in enumerate(row):
            if not ownership.scales(w.t):
                continue
            for i in range(max(0, j - 3), j + 1):
                match = row[i : j + 1]
                raw = ownership.physical.text(match)
                if SCALE.fullmatch(raw) and all(
                    paper.words[z.i].get("origin") == "native" for z in match
                ):
                    if not (
                        all(z.i in header for z in match)
                        or (n == paper.which[head[0]] and w.r < words[head[0]].left)
                    ):
                        return None
                    marks.append((raw, [z.i for z in match]))
                    break
    return marks[0] if len(marks) == 1 else None


def attach(doc, report, index, stats):
    """Augment the derived lookup metadata, retaining its original caption and word IDs."""
    pages = {p["number"]: p for p in doc["pages"]}
    papers = {}
    for t in report["tables"]:
        meta = index["tables"][t["id"]]
        if (
            meta.get("ownership_review")
            or "context_overlaps_previous_table" in meta["review"]
            or not meta["title"]
            or ownership.scales(meta["unit"])
        ):
            continue
        n = t["page"]
        if n not in papers:
            papers[n] = ownership.custody.Paper(pages[n])
        evidence = unit_line(t, papers[n])
        if not evidence:
            continue
        raw, ids = evidence
        if ledger.reader.bound(pages[n], ids) != raw:
            raise ValueError("Scale word mismatch")
        meta["heading_unit"] = dict(
            page=n, words=ids, original_unit=meta["unit"], original_context=meta["context_word_ids"]
        )
        meta["context_word_ids"] = list(dict.fromkeys(meta["context_word_ids"] + ids))
        meta["unit"] = " | ".join(v for v in (meta["unit"], raw) if v)
        stats["unit_from_heading"] += 1
    return index
