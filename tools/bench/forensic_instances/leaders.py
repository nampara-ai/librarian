"""Separate follow-up. Veto phantom money columns made of label dot leaders."""

import re
from collections import Counter
from copy import deepcopy
from statistics import median

import ledger

annual_rows = ledger.annual_rows
bridge = annual_rows.bridge
p = annual_rows.p

LEADER = re.compile(r"[.·]{6,}$")


def proposal(t, page):
    if (
        t["columns"][0]
        or t["header_word_ids"][0]
        or not all(t["columns"][1:])
        or len(t["columns"]) < 3
        or t["header_page"] != t["page"]
        or "incomplete_heading" not in t["review"]
        or not t["rows"]
    ):
        return None
    words = page["words"]
    lines, which = bridge.geometry.row_index(page)
    grid = (lines, which, {w.i: w for row in lines for w in row})
    marks = []
    attached = []
    for r in t["rows"]:
        if r["values"][0] is not None or r["formats"][0] is not None or not r["label_word_ids"]:
            return None
        stub = r["label_word_ids"][-1]
        ids = r["word_ids"][0]
        if not ids:
            if LEADER.search(words[stub]["text"]):
                attached.append(stub)
            continue
        if len(ids) != 1:
            return None
        i = ids[0]
        s = words[i]
        if not LEADER.fullmatch(s["text"]) or s.get("origin") != "native":
            return None
        x = s["bbox"]["x"]
        last = words[stub]["bbox"]
        if not -0.1 <= x - (last["x"] + last["w"]) <= s["size"] or which[i] != which[stub]:
            return None
        if s["bbox"]["w"] < 2 * s["size"] or not any(g for g in r["word_ids"][1:]):
            return None
        marks.append(i)
    if len(marks) < 3:
        return None
    ends = [words[i]["bbox"]["x"] + words[i]["bbox"]["w"] for i in marks + attached]
    em = median(words[i]["size"] for i in marks)
    if em <= 0:
        return None
    if max(ends) - min(ends) > em or max(ends) >= t["positions"][1] - em:
        return None
    if len({round(words[i]["bbox"]["x"] / em) for i in marks}) < 2:
        return None
    new = deepcopy(t)
    for k in ("positions", "columns", "header_word_ids"):
        new[k] = new[k][1:]
    used = {i for r in t["rows"] for g in [r["label_word_ids"], *r["word_ids"]] for i in g}
    for r in new["rows"]:
        g = r["word_ids"][0]
        if g:
            r["label_word_ids"].extend(g)
            r["label"] = bridge.reader.bound(page, r["label_word_ids"])
        # Long descriptions may wrap before the dots. A preceding line
        # must use most of the independently measured label width.
        ids = r["label_word_ids"]
        line_no = which[ids[0]]
        if line_no and len({which[i] for i in ids}) == 1 and LEADER.search(r["label"]):
            previous = lines[line_no - 1]
            start = grid[2][ids[0]]
            edge = median(ends)
            if (
                0 <= edge - previous[-1].r <= (edge - start.left) * 0.15
                and abs(previous[0].left - start.left) < em / 2
                and start.y - previous[0].y < 1.5 * em
                and not used.intersection(p.ids(previous))
                and all(words[w.i]["font"] == words[ids[0]]["font"] for w in previous)
                and not previous[-1].t.endswith((":", "."))
                and not p.parse(previous[-1].t)
            ):
                r["label_word_ids"] = p.ids(previous) + ids
                r["label"] = bridge.reader.bound(page, r["label_word_ids"])
                r["wrapped_leader"] = True
                used.update(p.ids(previous))
        for k in ("values", "formats", "word_ids"):
            r[k] = r[k][1:]
    if not annual_rows.annual(new, *grid) or not annual_rows.lanes(new, grid[2]):
        return None
    new["review"] = [v for v in new["review"] if v != "incomplete_heading"] + ["dot_leader"]
    new["leader_evidence"] = dict(prior=t["positions"], marks=marks, attached=attached)
    return new


def revise(doc, prior, stats):
    if (
        len(doc["pages"]) != 1
        or prior["limits"]
        or prior["tables"]
        or len(prior["withheld"]) != 1
        or len(doc["pages"][0]["words"]) > p.MAX_WORDS
    ):
        return prior
    t = prior["withheld"][0]
    if not t["columns"]:
        return prior
    new = proposal(t, doc["pages"][0])
    if not new:
        return prior
    projected = ledger.reader.project(doc, complete_paths=True, extract=lambda _: ([new], None))
    if projected["withheld"]:
        return prior
    projected.update({k: prior[k] for k in ("source_blake3", "layout_blake3", "mode")})
    ledger.reader.verified(doc, projected)
    stats["corrected_tables"] += 1
    stats["leader_tokens"] += len(new["leader_evidence"]["marks"])
    return annual_rows.adjust(doc, projected, stats)


def falsify(doc, prior):
    """A real amount, omission or free-floating mark must prevent release."""
    if revise(doc, prior, Counter()) is prior:
        return Counter()
    guards = Counter()
    t = prior["withheld"][0]
    for r in t["rows"]:
        if not r["word_ids"][0]:
            continue
        i = r["word_ids"][0][0]
        for text in ("...", "\u2014", "0", "(101)"):
            changed = deepcopy(doc)
            changed["pages"][0]["words"][i]["text"] = text
            if revise(changed, prior, Counter()) is not prior:
                raise ValueError("Admitted competing marker")
            guards["marker_vetoes"] += 1
        changed = deepcopy(doc)
        changed["pages"][0]["words"][i]["bbox"]["x"] += 2 * changed["pages"][0]["words"][i]["size"]
        if revise(changed, prior, Counter()) is not prior:
            raise ValueError("Detached leader")
        guards["detached_vetoes"] += 1
    return guards
