"""Isolated caption recovery for unambiguous single-sheet annual cash statements."""

import re

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_receipts import pipeline  # noqa: E402

physical = pipeline.cash.p
ledger = pipeline.ledger
ENTITY = re.compile(
    r"[\w&.,'’()/ -]+\s(?:inc\.?|corporation|company|incorporated|limited|plc|corp\.?|l\.?p\.?|llc|ltd\.?)"
    r"(?:\s+(?:and|&)\s+subsidiaries)?",
    re.I,
)
STATEMENT = re.compile(
    r"(?:(?:consolidated|combined|condensed)\s+)*statements? of cash flows?", re.I
)
PERIOD = re.compile(
    r"(?:(?:for )?(?:the )?)?(?:fiscal )?years? (?:ended|ending)\s+[a-z]+\s+\d{1,2},?", re.I
)


def proof(page, table, meta):
    """Admit a two-line caption in front of a complete printed annual header."""
    if any(
        source.get(k) for source in (table, meta) for k in ("title", "unit", "context_word_ids")
    ):
        return None
    if (
        table["page"] != table["header_page"]
        or table["page"] != page["number"]
        or meta["header_word_ids"] != table["header_word_ids"]
        or meta.get("ownership_review")
        or "context_overlaps_previous_table" in meta["review"]
        or "arbitrated" not in meta["review"]
    ):
        return None
    paper = pipeline.cash.custody.Paper(page)
    groups = [{i for g in col for i in g} for col in table["header_word_ids"]]
    if len(groups) < 2 or not all(groups):
        return None
    ids = set.union(*groups)
    lines = paper.lines
    if min(paper.which[i] for i in ids) != 2:
        return None
    issuer, statement, period = lines[:3]
    if (
        not ENTITY.fullmatch(physical.text(issuer))
        or re.search(
            r"\b(?:to|from|due|on behalf|formerly|successor|predecessor|prepared|issued|versus|for|by|auditor|beneficiary|source|regarding|regards|subsidiary|division|parent|related|note|notes|including)\b",
            physical.text(issuer),
            re.I,
        )
        or sum(
            bool(ENTITY.fullmatch(physical.text(issuer[:i])))
            for i in range(2, len(issuer) + 1)
            if issuer[i - 1].t.lower() != "subsidiaries"
        )
        != 1
        or any(w.t[:1].islower() and w.t.lower() not in {"and", "of", "the"} for w in issuer)
        or not STATEMENT.fullmatch(physical.text(statement))
        or not PERIOD.fullmatch(physical.text(period))
        or not set(physical.ids(period)) <= set.intersection(*groups)
    ):
        return None
    if any(
        abs((line[0].left + line[-1].r) - page["width"]) > page["width"] / 4
        for line in (issuer, statement)
    ):
        return None
    if any(
        not (0 < b[0].y - a[0].y <= 3 * max(a[0].em, b[0].em))
        for a, b in ((issuer, statement), (statement, period))
    ):
        return None
    title, unit, words = physical.context(lines, 2)
    if unit or words != physical.ids(issuer) + physical.ids(statement):
        return None
    if any(page["words"][i].get("origin") != "native" for i in ids.union(words)):
        return None
    scale = pipeline.denomination.unit_line(table, paper)
    if not scale or not set(scale[1]) <= set.intersection(*groups):
        return None
    if ledger.reader.bound(page, scale[1]) != scale[0]:
        return None
    return title, words, scale


def select(doc, report, h, stats):
    """Propose a derived view. Preserve every amount, address, hold and source."""
    idx, used = pipeline.select(doc, report, h, stats)
    if (
        used
        or report["limits"]
        or len(doc["pages"]) != 1
        or len(report["tables"]) != 1
        or report["withheld"]
        or len(idx["tables"]) != 1
    ):
        return idx, used
    table = report["tables"][0]
    key = table["id"]
    meta = idx["tables"].get(key)
    if not meta:
        return idx, used
    found = proof(doc["pages"][0], table, meta)
    if not found:
        return idx, used
    title, words, (unit, marks) = found
    repaired = dict(
        meta,
        title=title,
        unit=unit,
        context_word_ids=words + marks,
        caption_proof=dict(
            page=table["page"], title_words=words, unit_words=marks, original=ledger.digest(meta)
        ),
    )
    stats.update(caption_recovered=1)
    return dict(idx, tables={key: repaired}), used
