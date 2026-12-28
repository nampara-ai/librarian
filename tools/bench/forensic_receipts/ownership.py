"""A second check on the physical scope of a verified financial proposal."""

import re
import sys
from copy import deepcopy
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "forensic_witness"))
import custody  # noqa: E402

ledger = custody.ledger
physical = custody.physical
SCALE = re.compile(r"\b(thousand|million|billion|trillion)s?\b", re.I)


def scales(text):
    return {s.lower() for s in SCALE.findall(text)}


def period(table, paper):
    years, bad = ledger.dates(table, paper.page)
    if bad or len(years) < 2:
        return ()
    return tuple(
        next(i for g in path for i in g if ledger.annual([paper.words[i]["text"]]) == y)
        for y, path in zip(years, table["header_word_ids"], strict=True)
    )


def substitute_years(line, xs, pitch):
    """A distinct annual heading in the same printed lanes challenges an older heading."""
    marks = [w for w in line if physical.YEAR.fullmatch(w.t)]
    if len(marks) < len(xs):
        return []
    hits = []
    for x in xs:
        local = [m for m in marks if abs(m.x - x) < pitch / 2]
        if len(local) != 1:
            return []
        hits.append(local[0])
    years = [int(w.t[:4]) for w in hits]
    if len(set(years)) != len(years) or len({a < b for a, b in pairwise(years)}) != 1:
        return []
    return hits


def scope(paper, t):
    """Independently test captions and periods against the local body, including lost tables."""
    words = paper.words
    body = [
        i
        for r in t["rows"]
        for g in r["word_ids"]
        for i in g
        if any(c.isdigit() for c in words[i]["text"])
    ]
    if not body:
        return {}
    top = min(paper.which[i] for i in body)
    issues = {}
    ctx = t["context_word_ids"]
    # A title or unit used as an introductory caption cannot be sourced
    # from a different schedule below this one's first row.
    bottom = max(paper.which[i] for i in body)
    # Inside the schedule the projection may also retain section captions.
    # Keep those, while refusing a scale introduced after the first amount.
    late = [
        i
        for i in ctx
        if paper.which[i] > bottom or (paper.which[i] >= top and scales(words[i]["text"]))
    ]
    if late:
        issues["context_after_body"] = late
    if t["header_page"] != t["page"]:
        return issues
    head = period(t, paper)
    if not head:
        return issues
    xs = tuple(ledger.point(words[i])[0] for i in head)
    pitch = min(b - a for a, b in pairwise(xs))
    start = max(paper.which[i] for i in head)
    years = tuple(words[i]["text"][:4] for i in head)
    for line in paper.lines[start + 1 : top]:
        hits = substitute_years(line, xs, pitch)
        if hits and tuple(w.t[:4] for w in hits) != years:
            issues["intervening_period"] = [w.i for w in hits]
            break

    # Restrict the local caption to the horizontal extent of this schedule.
    # A parallel table can contribute words to the same physical line.
    labels = [i for r in t["rows"] for i in r["label_word_ids"]]
    if not labels:
        return issues
    left = min(words[i]["bbox"]["x"] for i in labels)
    right = xs[-1] + pitch / 2
    evidence = [w.i for w in paper.lines[start] if left <= w.x < xs[0] and w.i not in head]
    unit = scales(t["unit"])
    # Parallel schedules may show different scales on the same baseline.
    # An outside caption alone is inconclusive (a shared title may be
    # centered). Require competing scale words in the local horizontal span.
    for row in {paper.which[i] for i in ctx if scales(words[i]["text"])}:
        claimed = [w for w in paper.lines[row] if w.i in ctx and scales(w.t)]
        local_marks = [w for w in paper.lines[row] if left <= w.x < right and scales(w.t)]
        if (
            local_marks
            and not any(left <= w.x < right for w in claimed)
            and scales(physical.text(local_marks)) != scales(physical.text(claimed))
        ):
            issues["parallel_scale_conflict"] = [w.i for w in local_marks]
            break
    local = scales(ledger.reader.bound(paper.page, evidence))
    if unit and local and unit != local:
        issues["period_scale_conflict"] = evidence
    # A proposal can import an earlier scale, bypassing the one printed
    # immediately above the new schedule. Search the gap for an explicit unit.
    if unit and ctx:
        last = max((paper.which[i] for i in ctx if scales(words[i]["text"])), default=start)
        for line in paper.lines[last + 1 : start]:
            subset = [w for w in line if left <= w.x < right]
            if any(any(c.isdigit() for c in w.t) for w in subset):
                continue
            local = scales(physical.text(subset))
            if local and local != unit:
                issues["intervening_scale"] = [w.i for w in subset]
                break
    return issues


def sign(paper, record, cell, positions):
    """Follow a contiguous run of currency and sign tokens inside the cell."""
    ids = cell["words"]
    j = cell["column"]
    edges = record.get("edges") or ()
    if len(edges) == len(positions) + 1:
        lo, hi = edges[j : j + 2]
    elif len(positions) > 1 and all(a < b for a, b in pairwise(positions)):
        # Without rules restrict the check to the closest annual lane.
        x = positions[j]
        lo = (positions[j - 1] + x) / 2 if j else x - (positions[1] - x) / 2
        hi = (
            (positions[j + 1] + x) / 2 if j + 1 < len(positions) else x + (x - positions[j - 1]) / 2
        )
    else:
        return []
    if not ids or len({paper.which[i] for i in ids}) != 1:
        return []
    line = paper.lines[paper.which[ids[0]]]
    if not all(lo < line[paper.place[i]].x < hi for i in ids):
        return []
    for side, step in ((ids[0], -1), (ids[-1], 1)):
        a = paper.place[side] + step
        while 0 <= a < len(line):
            token = line[a]
            text = token.t.translate(physical.NEG)
            if not (lo < token.left < token.r < hi) or any(
                c not in physical.CURRENCY + "-()" for c in text
            ):
                break
            if "-" in text or ("(" if step < 0 else ")") in text:
                return [token.i]
            a += step
    return []


def protect(doc, report, idx, stats):
    """Apply after cash.index. Preserve all prior findings and word references."""
    out = deepcopy(idx)
    tables = {t["id"]: t for t in report["tables"]}
    pages = {p["number"]: p for p in doc["pages"]}
    papers = {}
    affected = {}
    for key, t in tables.items():
        pn = t["page"]
        if pn not in papers:
            papers[pn] = custody.Paper(pages[pn])
        faults = scope(papers[pn], t)
        if faults:
            meta = out["tables"][key]
            meta["ownership_review"] = faults
            meta["review"].extend(reason for reason in faults if reason not in meta["review"])
            affected[key] = list(faults)
    for r in out["rows"]:
        t = tables[r["table"]]
        source = t["rows"][r["row"]]
        for c in r["cells"]:
            reasons = list(affected.get(r["table"], ()))
            missing = sign(papers[r["page"]], source, c, t["positions"])
            if missing:
                c["unclaimed_sign_words"] = missing
                reasons.append("unclaimed_sign")
            for reason in reasons:
                if reason not in c["review"]:
                    c["review"].append(reason)
                    stats[reason] += 1
    return out
