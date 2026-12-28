"""Bind proved cash movements to the two physical caption blocks."""

import re
import unicodedata

import custody

p = custody.physical
YEAR = re.compile(r"(?<!\d)(?:19|20)\d{2}(?!\d)")
UNIT = re.compile(r"\b(thousand|million|billion|trillion)s?\b", re.I)
ISO = re.compile(r"\b(USD|EUR|GBP|CAD|AUD|JPY|CHF|INR|CNY|HKD|NZD)\b", re.I)
MONEY = {"€": "EUR", "£": "GBP", "₹": "INR"}
ALIASES = {"corp": "corporation", "inc": "incorporated", "ltd": "limited", "co": "company"}
HEADING = re.compile(
    r"(?:(?:consolidated|condensed|combined|unaudited) )*(?:statements? of )?cash flows?", re.I
)
ACTIVITY = re.compile(r"(?:cash flows? from )?(?:operating|financing|investing) activities", re.I)
DATE = re.compile(
    r"(?:(?:for )?(?:the )?(?:fiscal )?years? (?:ending|ended) )?(?:jan(?:uary)?|feb(?:ruary)?|mar(?:ch)?|apr(?:il)?|may|jun(?:e)?|jul(?:y)?|aug(?:ust)?|sep(?:tember)?|oct(?:ober)?|nov(?:ember)?|dec(?:ember)?)\.?\s+\d{1,2}\b",
    re.I,
)


def plain(raw):
    text = unicodedata.normalize("NFKC", raw).casefold()
    text = re.sub(r"\b(?:continued|cont['’]?d)\b", "", text)
    return " ".join(ALIASES.get(w, w) for w in re.findall(r"[^\W_]+|&", text))


def scope(lines):
    raw = [p.text(line) for line in lines]
    scale = {s.casefold() for text in raw for s in UNIT.findall(text)}
    currency = {s.upper() for text in raw for s in ISO.findall(text)}
    currency.update(MONEY[c] for text in raw for c in text if c in MONEY)
    dates = {tuple(m.group().casefold().split()[-2:]) for text in raw for m in DATE.finditer(text)}
    return dict(
        words=[p.ids(line) for line in lines],
        scales=sorted(scale),
        currencies=sorted(currency),
        dates=sorted(map(list, dates)),
    )


def first(paper, rows):
    return min(paper.which[i] for r in rows for g in r["word_ids"] for i in g)


def binding(left, right, a, b, years, proof, edges):
    """Use the original physical lines even if proposal metadata is empty."""
    lines = left.lines[: first(left, a)]
    start = first(right, b)
    # A first-row description can start one line above the first amount.
    # Only exclude words the reparsed row consumes, with a grammatical
    # continuation on the numeric baseline. Scope declarations stay visible.
    if start and b[0].get("joined_stub"):
        prev = right.lines[start - 1]
        raw = p.text(prev)
        if (
            set(p.ids(prev)) <= set(b[0]["label_word_ids"])
            and right.lines[start][0].t[:1].islower()
            and not (YEAR.search(raw) or UNIT.search(raw) or ISO.search(raw))
            and not re.search(
                r"\b(division|company|inc|partnership|corp|corporation|llc|statement|consolidated|fiscal)\b",
                raw,
                re.I,
            )
        ):
            start -= 1
    other = right.lines[:start]
    source = scope(lines)
    child = scope(other)
    reasons = set()
    for key in ("scales", "currencies", "dates"):
        if (
            len(source[key]) > 1
            or len(child[key]) > 1
            or (child[key] and source[key] and child[key] != source[key])
        ):
            reasons.add("conflicting_" + key)
    if child["scales"] and not source["scales"]:
        reasons.add("unbound_scale")
    # Every otherwise unexplained caption must have its own counterpart.
    # Keep punctuation-insensitive legal abbreviations, never fuzzy name matches.
    previous = {plain(p.text(line)) for line in lines}
    for line in other:
        text = p.text(line)
        phrase = plain(text)
        ys = YEAR.findall(text)
        if ys and (
            len(ys) > 1 or re.search(r"\b(years?|ended|fiscal|as of|quarter)\b", text, re.I)
        ):
            if ys != list(years):
                reasons.add("conflicting_period")
            if not re.search(r"\byears?\s+ended\b", text, re.I):
                reasons.add("independent_heading")
        if (
            phrase in previous
            or not phrase
            or phrase == "table of contents"
            or ACTIVITY.fullmatch(phrase)
        ):
            continue
        if HEADING.fullmatch(phrase):
            if any(HEADING.fullmatch(x) for x in previous):
                reasons.add("statement_scope")
            continue
        if ys == list(years) and re.fullmatch(
            r"(?:for )?(?:the )?(?:fiscal )?years? ended [a-z]+ \d{1,2}(?:(?: and)? \d{4})+", phrase
        ):
            continue
        if UNIT.search(text) and re.fullmatch(
            r"(?:(?:amounts?|dollars?|in|usd|eur|gbp|cad|aud|jpy|chf|inr|cny|hkd|nzd) )*(?:thousand|million|billion|trillion)s?",
            phrase,
        ):
            continue
        reasons.add("unmatched_caption")
    # A row of year-shaped numbers can also be signed currency. Only the
    # reconciled cash bridge can justify treating such a band as amounts.
    proved = set()
    for k in ("opening", "closing", "movement"):
        j = proof.get(k)
        if type(j) is int and 0 <= j < len(b):
            r = b[j]
            if re.search(r"\b(?:cash|beginning|end|change|decrease|increase)\b", r["label"], re.I):
                proved.update(i for g in r["word_ids"] for i in g)
    for line in right.lines[start:]:
        nums = [
            w
            for w in line
            if re.fullmatch(r"[12]\d{3}", w.t) and w.r >= edges[0] - (edges[1] - edges[0]) / 2
        ]
        if len(nums) >= 2 and any(w.i not in proved for w in nums):
            reasons.add("independent_heading")
        text = p.text(line)
        if re.search(
            r"\bstatements? of (?:income|operations|equity|earnings|cash flows?)\b|\bbalance sheets?\b",
            text,
            re.I,
        ) or (
            UNIT.search(text)
            and re.search(r"\bin\s+(?:thousands?|millions?|billions?|trillions?)\b", text, re.I)
        ):
            reasons.add("intervening_scope")
    if reasons:
        return None, sorted(reasons)
    return dict(
        opening=source,
        continuation=child,
        periods=list(years),
        header_page=left.page["number"],
        local_page=right.page["number"],
    ), []


def context(paper, link):
    groups = link["continuation"]["words"]
    lines = [p.PAGE.sub("", custody.ledger.reader.bound(paper.page, ids)).strip() for ids in groups]
    return dict(
        context_word_ids=[i for ids in groups for i in ids],
        title=" | ".join(lines),
        unit=" | ".join(s for s in lines if p.SCALE.search(s)),
    )
