"""Reclaim individually withheld currency groups when every annual slot is printed."""

import re
from copy import deepcopy

from forensic_receipts import census

ledger = census.ledger
p = census.p
annual = census.annual


def row_at(paper, n, edges, occupied):
    from cash import parts

    line = paper.lines[n]
    pair = parts(line, edges)
    if not pair:
        return None
    label, cells = pair
    if not label or not any(c.isalpha() for w in label for c in w.t):
        return None
    if not all(ids and paper.words[ids[0]]["text"].strip() in annual.CASH for ids, _, _ in cells):
        return None
    if len({paper.words[ids[0]]["text"].strip() for ids, _, _ in cells}) != 1:
        return None
    if any(paper.words[w.i].get("origin") != "native" for w in line):
        return None
    # The dollars and years in a continued description are left of the
    # amount grid. Require an unfinished clause and an adjacent conjunction.
    wrapped = False
    if label[0].t.casefold() in {"and", "or", "including", "of", "for"}:
        prior = paper.lines[n - 1] if n else []
        if (
            not prior
            or not prior[-1].t.endswith(",")
            or not prior[0].t[:1].isupper()
            or prior[-1].r >= edges[0] - (edges[1] - edges[0]) / 2
            or label[0].y - prior[0].y > 2 * label[0].em
            or abs(label[0].left - prior[0].left) > label[0].em * 1.5
            or any(w.i in occupied or paper.words[w.i].get("origin") != "native" for w in prior)
        ):
            return None
        label = prior + label
        wrapped = True
    if not label[0].t[:1].isupper() or re.search(
        r"\b(?:year|period)s? ended\b", p.text(label), re.I
    ):
        return None
    if any(paper.fault(p.ids(label), g, []) for g, v, _ in cells if v is not None):
        return None
    return dict(
        label=p.text(label),
        label_word_ids=p.ids(label),
        ordinal_word_ids=[],
        prefix="",
        word_ids=[g for g, _, _ in cells],
        values=[v for _, v, _ in cells],
        formats=[s for _, _, s in cells],
        joined_stub=wrapped,
        bounded=False,
    )


def repair(t, paper, words, stats):
    if (
        not census.local_annual(t)
        or not t["held_word_ids"]
        or not paper.context(t)
        or not paper.year_row(t)
    ):
        return None
    edges = annual.lanes(t, words)
    if not edges:
        return None
    held = t["held_word_ids"]
    eligible = {i for g in held for i in g}
    occupied = {
        i
        for r in t["rows"]
        for g in [r["label_word_ids"], r["ordinal_word_ids"], *r["word_ids"]]
        for i in g
    }
    if occupied & eligible:
        return None
    by_line = {}
    for r in t["rows"]:
        lines = census.line_of(r, paper.which)
        if len(lines) != 1 or next(iter(lines)) in by_line:
            return None
        by_line[next(iter(lines))] = r
    if len(by_line) < 3 or sorted(by_line) != list(by_line):
        return None
    released = set()
    for n in sorted({paper.which[i] for i in eligible}):
        if not min(by_line) <= n <= max(by_line):
            continue
        candidate = row_at(paper, n, edges, occupied)
        if not candidate:
            continue
        previous = by_line.get(n)
        if previous:
            if (
                previous["label_word_ids"] != candidate["label_word_ids"]
                or previous["ordinal_word_ids"]
                or any(
                    ids and ids != new
                    for ids, new in zip(previous["word_ids"], candidate["word_ids"], strict=True)
                )
            ):
                continue
            missing = {i for g in candidate["word_ids"] for i in g} - occupied
        else:
            if any(
                occupied.intersection(g)
                for g in [candidate["label_word_ids"], *candidate["word_ids"]]
            ):
                continue
            missing = set(p.ids(paper.lines[n]))
        if (
            not missing
            or not missing <= eligible
            or any(missing.intersection(g) and set(g) - missing for g in held)
        ):
            continue
        candidate["released_word_ids"] = sorted(missing)
        released.update(missing)
        by_line[n] = candidate
    if not released:
        return None
    revised = deepcopy(t)
    revised["rows"] = [by_line[n] for n in sorted(by_line)]
    revised["held_word_ids"] = [g for g in held if not released.intersection(g)]
    if not revised["held_word_ids"]:
        revised["review"] = [v for v in revised["review"] if v != "unassigned_operand"]
    revised["review"].append("complete_currency_grid")
    stats["reclaimed_rows"] += len(revised["rows"]) - len(t["rows"])
    stats["reclaimed_words"] += len(released)
    return revised


def revise(doc, report, stats):
    if report["limits"]:
        return report
    protected = {t["header_page"] for t in report["tables"] if t["header_page"] != t["page"]}
    protected.update(t["page"] for t in report["withheld"])
    changes = {}
    for batch, paper, words in census.sheets(doc, report):
        if len(batch) == 1 and batch[0]["page"] not in protected:
            t = batch[0]
            new = repair(t, paper, words, stats)
            if new:
                changes[t["id"]] = new
    if not changes:
        return report
    by_page = {}
    for t in report["tables"] + report["withheld"]:
        by_page.setdefault(t["page"], []).append(deepcopy(changes.get(t["id"], t)))
    # All unrelated tables, including withheld records, must keep their identities.
    for tables in by_page.values():
        tables.sort(key=lambda t: int(t["id"].rsplit("s", 1)[-1]))
    candidate = ledger.reader.project(
        doc, complete_paths=True, extract=lambda page: (by_page.get(page["number"], []), None)
    )
    candidate.update({k: report[k] for k in ("mode", "source_blake3", "layout_blake3")})
    for side in ("tables", "withheld"):
        old = {t["id"]: t for t in report[side]}
        now = {t["id"]: t for t in candidate[side]}
        if old.keys() != now.keys() or any(
            old[k]["rows"] != now[k]["rows"] for k in old.keys() - changes.keys()
        ):
            return report
    ledger.reader.verified(doc, candidate)
    return candidate
