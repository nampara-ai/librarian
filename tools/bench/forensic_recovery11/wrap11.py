"""Development-only continuation aliases for unowned rows with dot leaders.

Input is the audited research view. Retain every existing refusal. Add a second
possible account name when the next word physically overflows the leading line.
Both spellings demand an explicit address. A second check records internal
period qualifiers supported by neighboring columns. Neither check supplies money.
"""

import re
import sys
from collections import defaultdict
from itertools import pairwise
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_recovery11 import absent  # noqa: E402

p = absent.p
ledger = absent.ledger


def prefix(paper, ids, claimed):
    n = paper.which[ids[0]]
    if n == 0:
        return []
    stub = paper.lines[n][: len(ids)]
    if p.ids(stub) != ids or not re.fullmatch(r"[.·…]{3,}", stub[-1].t):
        return []
    prior = paper.lines[n - 1]
    if len(prior) < 2 or len(stub) < 2:
        return []
    if any(w.i in claimed or paper.words[w.i].get("origin") != "native" for w in prior + stub):
        return []
    if (
        absent.DATE.search(p.text(prior))
        or not prior[-1].t[-1:].isalpha()
        or not stub[0].t[:1].isalpha()
    ):
        return []
    if any(not any(c.isalpha() for c in w.t) for w in prior):
        return []
    em = stub[0].em
    spare = stub[-1].r - prior[-1].r
    if (
        em > 0
        and all(abs(w.em - em) <= 0.1 * em for w in prior + stub)
        and abs(prior[0].left - stub[0].left) <= 0.5 * em
        and 0 < stub[0].y - prior[0].y <= 1.25 * em
        and 0 <= spare < min(stub[0].r - stub[0].left, 1.5 * em)
    ):
        return prior
    return []


def qualified(line, edges):
    split = absent.cash.parts(line, edges)
    if not split:
        return None
    stub, cells = split
    if len(stub) < 3 or any(not g or v is None for g, v, _ in cells):
        return None
    bare = p.text(stub)
    label = bare.rstrip(".·… ")
    if len(bare[len(label) :].replace(" ", "")) < 3:
        return None
    match = absent.DATE.search(label)
    if (
        not match
        or sum(word.isalpha() for word in label[: match.start()].split()) < 2
        or absent.DATE.match(label)
    ):
        return None
    if re.search(r"\d|[:;]", label) or any(absent.YEAR.fullmatch(w.t.strip("$(),")) for w in line):
        return None
    return p.ids(stub), [g for g, _, _ in cells]


def qualifiers(paper, flags, claimed):
    """Review internal period words on dot-led accounts backed by two other rows."""
    words = {w.i: w for line in paper.lines for w in line}
    lanes = defaultdict(list)
    blocked = set(claimed)
    for flag in flags:
        ids = flag["label_words"]
        blocked.update(ids)
        groups = flag["groups"]
        for g in groups:
            blocked.update(g)
        if len(groups) < 2:
            continue
        edges = [words[g[-1]].r for g in groups]
        if any(y - x < 3 * words[ids[0]].em for x, y in pairwise(edges)):
            continue
        lanes[paper.which[groups[0][-1]]].append(edges)
    for n, line in enumerate(paper.lines):
        if not absent.DATE.search(p.text(line)) or any(
            w.i in blocked or paper.words[w.i].get("origin") != "native" for w in line
        ):
            continue
        votes = defaultdict(set)
        for j in range(max(0, n - 12), min(len(paper.lines), n + 13)):
            if j == n:
                continue
            for edges in lanes.get(j, []):
                pair = qualified(line, edges)
                if pair:
                    ids, groups = pair
                    votes[tuple(ids), tuple(map(tuple, groups))].add(j)
        if len(votes) == 1:
            (((ids, groups), peers),) = votes.items()
            if len(peers) >= 2:
                yield dict(
                    page=paper.page["number"],
                    label_words=list(ids),
                    groups=list(map(list, groups)),
                    support=sorted(peers),
                )


def augment(doc, idx):
    """Attach review-only aliases, preserving all source word IDs."""
    if idx.get("source_blake3", doc["source_blake3"]) != doc["source_blake3"]:
        raise ValueError("Unbound source")
    if "continuation_aliases" in idx:
        return idx
    if not idx.get("unassigned_rows"):
        return idx
    by_page = defaultdict(list)
    reserved = defaultdict(set)
    for row in idx["rows"]:
        reserved[row["page"]].update(absent.ownership([row]))
    for flag in idx.get("unassigned_rows", []):
        by_page[flag["page"]].append(flag)
    aliases = []
    qualified_rows = []
    guards = {k: list(v) for k, v in idx.get("unresolved_accounts", {}).items()}
    for page in doc["pages"]:
        pn = page["number"]
        if pn not in by_page:
            continue
        paper = absent.cash.custody.Paper(page)
        for z in qualifiers(paper, by_page[pn], reserved[pn]):
            ids = z["label_words"]
            name = absent.census.key(" ".join(page["words"][i]["text"] for i in ids))
            if [pn, ids] not in guards.setdefault(name, []):
                guards[name].append([pn, ids])
            qualified_rows.append(z)
        for flag in by_page[pn]:
            ids = flag["label_words"]
            start = prefix(paper, ids, reserved[pn])
            if not start:
                continue
            full = p.ids(start) + ids
            name = absent.census.key(" ".join(page["words"][i]["text"] for i in full))
            if [pn, full] not in guards.setdefault(name, []):
                guards[name].append([pn, full])
            aliases.append(dict(page=pn, suffix=ids, label_words=full, groups=flag["groups"]))
    if not aliases and not qualified_rows:
        return idx
    out = dict(
        idx,
        unresolved_accounts=guards,
        continuation_aliases=aliases,
        qualified_locations=qualified_rows,
    )
    if "view_digest" in idx:
        out["view_digest"] = ledger.digest(
            [idx["base_projection"], idx["rows"], idx["tables"], guards]
        )
    return out
