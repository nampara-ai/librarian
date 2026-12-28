"""Read-only printed sums over an experimental financial projection.

All arithmetic is integer fixed point. No unit conversion, sign selection,
imputation or subset search. The output identifies equations for review.
"""

import re
from collections import Counter, defaultdict
from dataclasses import dataclass
from itertools import pairwise

# A spare decimal place represents one half of the smallest printed unit.
POINT = 19
MAX_WORK = 100_000
NUMBER = re.compile(r"([+-]?)([0-9]{1,38})(?:\.([0-9]{1,18}))?")
RATE = re.compile(
    r"%|‰|\b(?:percent(?:age)?s?|rates?|ratios?|bps|basis points?|per (?:share|unit))\b",
    re.I,
)
CURRENCY = re.compile(
    r"[$£€¥₹]|\b(?:USD|EUR|GBP|CAD|AUD|JPY|INR|CNY|CHF|HKD|NZD|dollars?|euros?|"
    r"sterling|yuan|yen|rupees?)\b",
    re.I,
)
SCALE = re.compile(r"\b(thousand|million|billion|trillion)s?\b", re.I)
SUBTOTAL = re.compile(r"^(?:grand )?(?:sub ?)?totals?\b|\b(?:grand total|subtotal)$")
EQUITY = re.compile(r"(?:(?:shareholders?|stockholders?|owners?) )?equity$")
OPEN = {"opening balance", "beginning balance", "initial balance", "balance at beginning"}
CLOSE = {"closing balance", "ending balance", "final balance", "balance at end"}


def _key(value):
    return " ".join(re.findall(r"\w+", value.casefold().replace("’", "").replace("'", "")))


def _display(value):
    whole, fraction = divmod(abs(value), 10**POINT)
    tail = str(fraction).zfill(POINT).rstrip("0")
    return ("-" if value < 0 else "") + str(whole) + ("." + tail if tail else "")


def _number(s):
    if not isinstance(s, str) or len(s) > 58 or not (m := NUMBER.fullmatch(s)):
        return None
    frac = m[3] or ""
    unit = 10 ** (POINT - len(frac))
    return (-1 if m[1] == "-" else 1) * int(m[2] + frac) * unit, unit // 2


def _dimension(text):
    raw = text.casefold()
    return bool(RATE.search(raw)), set(CURRENCY.findall(raw)), set(SCALE.findall(raw))


@dataclass(frozen=True)
class _Rule:
    name: str
    target: int
    terms: tuple[int, ...]
    identity: bool = False


def _named(labels):
    """Only unique, explicit line items with the same scope qualify."""
    groups = defaultdict(list)
    for i, label in enumerate(labels):
        name = label.removeprefix("total ")
        if name in ("assets", "liabilities"):
            groups[name].append(i)
        elif EQUITY.fullmatch(name):
            groups["equity"].append(i)
        elif name.startswith("liabilities ") and EQUITY.fullmatch(
            name.removeprefix("liabilities ").removeprefix("and ")
        ):
            groups["combined"].append(i)
    if len(groups["assets"]) == 1:
        target = groups["assets"][0]
        if len(groups["liabilities"]) == len(groups["equity"]) == 1:
            terms = (groups["liabilities"][0], groups["equity"][0])
            yield _Rule("balance_sheet", target, terms, True)
        if len(groups["combined"]) == 1:
            yield _Rule("balance_totals", target, (groups["combined"][0],), True)


def _rules(labels, horizontal):
    # Each disjoint run ends at its first explicit aggregate, empty label or
    # opening/closing boundary. Never extend a run until a sum happens to fit.
    identities = list(_named(labels))
    named = {item for rule in identities for item in (rule.target, *rule.terms)}
    start = 0
    for i, label in enumerate(labels):
        if not label:
            start = i + 1
        elif label in OPEN:
            start = i
        elif label in CLOSE or SUBTOTAL.search(label):
            if i - start >= 2 and not any(k in named for k in range(start, i)):
                if label in CLOSE:
                    if labels[start] in OPEN:
                        yield _Rule("rollforward", i, tuple(range(start, i)))
                else:
                    name = "row_total" if horizontal else "subtotal"
                    yield _Rule(name, i, tuple(range(start, i)))
            start = i + 1
    yield from identities


def _evaluate(table, cells, dimensions):
    context, stubs, headers = dimensions
    rate, symbols, scales = context
    symbols, scales = set(symbols), set(scales)
    numbers = []
    for r, c in cells:
        row = table["rows"][r]
        v = _number(row["values"][c])
        if v is None:
            return "missing_or_invalid"
        if row.get("formats") is not None:
            form = row["formats"][c]
            if form in ("$", "£", "€", "¥", "₹"):
                symbols.add(form)
            elif form != "amount":
                return "unknown_or_nonadditive_unit"
        for nonadditive, currency, scale in (stubs[r], headers[c]):
            rate |= nonadditive
            symbols.update(currency)
            scales.update(scale)
        numbers.append(v)
    if rate or len(symbols) > 1 or len(scales) > 1:
        return "unknown_or_nonadditive_unit"
    target, *terms = (n[0] for n in numbers)
    residual = sum(terms) - target
    bound = sum(n[1] for n in numbers)
    # A sole nonzero summand, a zero total or complete cancellation provides
    # weak evidence about how the publisher grouped a generic set of terms.
    evidence = target != 0 and sum(t != 0 for t in terms) >= 2
    return residual, bound, evidence, tuple(terms)


def _family(table, rule, horizontal, names, dimensions, unique):
    """Hold out each tested lane. Count distinct independent companion lanes."""
    coordinates = (rule.target, *rule.terms)
    family = []
    witnesses = {}
    eligible = set()
    signatures = {}
    for lane, name in enumerate(names):
        cells = [[lane, i] if horizontal else [i, lane] for i in coordinates]
        event = {
            "kind": "arithmetic_" + rule.name,
            "axis": "row" if horizontal else "column",
            "status": "ambiguous",
            "cells": cells,
        }
        result = _evaluate(table, cells, dimensions)
        if isinstance(result, str):
            event["reason"] = result
        elif not all(unique[0][r] and unique[1][c] for r, c in cells):
            event["reason"] = "ambiguous_owner"
        else:
            residual, bound, evidence, signature = result
            event.update(residual=_display(residual), rounding_bound=_display(bound))
            if not SUBTOTAL.search(name) and name not in CLOSE:
                eligible.add(lane)
            if not residual:
                if evidence or rule.identity:
                    event["status"] = "match"
                    if lane in eligible:
                        witnesses.setdefault(signature, lane)
                        signatures[lane] = signature
                else:
                    event["reason"] = "degenerate_sum"
            elif abs(residual) <= bound:
                event["reason"] = "compatible_with_rounding"
            elif rule.identity:
                event["status"] = "conflict"
            else:
                event["reason"] = "insufficient_peers"
        family.append(event)

    # Duplicate evidence vectors have one vote. Exclude all copies of the
    # current vector from its own support. Two representatives suffice to
    # exhibit one distinct witness in constant time per tested equation.
    representatives = list(witnesses.values())[:2]
    exposed = all(any(values) for values in zip(*witnesses, strict=True))
    for lane, event in enumerate(family):
        if not rule.identity:
            event["support"] = len(witnesses) - int(lane in signatures)
            if event["support"]:
                same = signatures[representatives[0]] == signatures.get(lane)
                event["witness"] = family[representatives[int(same)]]["cells"][0]
            peers = len(eligible) - int(lane in eligible)
            if event.get("reason") == "insufficient_peers" and 2 * len(witnesses) > peers:
                if exposed:
                    event["status"] = "conflict"
                    del event["reason"]
                else:
                    event["reason"] = "unobserved_term"
        yield event


def _intersections(events):
    # A term has coefficient +1. A printed result has coefficient -1.
    # Compare signed residuals at a unique overlap without assigning fault.
    claims = defaultdict(list)
    for i, event in enumerate(events):
        if event["status"] != "conflict":
            continue
        whole, _, tail = event["residual"].partition(".")
        amount = int(whole + tail.ljust(POINT, "0"))
        for k, cell in enumerate(event["cells"]):
            claims[tuple(cell)].append((i, amount if k else -amount))
    options = defaultdict(list)
    for cell, hits in claims.items():
        if len(hits) == 2:
            (a, x), (b, y) = hits
            if events[a]["axis"] != events[b]["axis"] and x == y:
                options[a].append((b, cell))
                options[b].append((a, cell))
    for neighbors in options.values():
        if len(neighbors) == 1:
            b, cell = neighbors[0]
            if len(options[b]) == 1:
                events[b]["intersection"] = list(cell)


def _scope(reason):
    return [{"kind": "arithmetic_scope", "status": "ambiguous", "cells": [], "reason": reason}]


def _unique(keys):
    counts = Counter(keys)
    return [bool(k) and counts[k] == 1 for k in keys]


def check(table):
    """Return source-addressed equations for one table. No equations gives []."""
    rows, paths = table["rows"], table["columns"]
    if not rows or not paths:
        return []
    if len(rows) * len(paths) > MAX_WORK:
        return _scope("input_limit")
    if any(
        not r
        or not r.get("values")
        or len(r["values"]) != len(paths)
        or (r.get("formats") is not None and len(r["formats"]) != len(paths))
        for r in rows
    ):
        return _scope("ragged")
    paths = [p or [] for p in paths]
    stubs = [r.get("label") or "" for r in rows]
    title = (table.get("title") or "") + " " + (table.get("unit") or "")
    if (
        len(title) > 4096
        or any(len(text) > 4096 for text in stubs)
        or any(len(p) > 64 or sum(len(t or "") for t in p) > 4096 for p in paths)
    ):
        return _scope("label_limit")
    headers = [" ".join(t or "" for t in p) for p in paths]
    labels = list(map(_key, stubs))
    keys = [tuple(_key(t or "") for t in p) for p in paths]
    leaves = [k[-1] if k else "" for k in keys]
    unique = (_unique(labels), _unique([k if all(k) else () for k in keys]))
    dimensions = _dimension(title), list(map(_dimension, stubs)), list(map(_dimension, headers))
    work = 0
    out = []
    # The horizontal rules operate within a single header family. Repeated
    # leaf labels across different parents are common in financial statements.
    cuts = [0]
    cuts.extend(i for i, (x, y) in enumerate(pairwise(keys), 1) if x[:-1] != y[:-1])
    cuts.append(len(paths))
    for horizontal in (False, True):
        ranges = pairwise(cuts) if horizontal else [(0, len(rows))]
        for first, end in ranges:
            names = leaves[first:end] if horizontal else labels
            for rule in _rules(names, horizontal):
                width = len(rows) if horizontal else len(paths)
                work += width * (len(rule.terms) + 1)
                if work > MAX_WORK:
                    return _scope("equation_limit")
                placed = _Rule(
                    rule.name,
                    first + rule.target,
                    tuple(first + i for i in rule.terms),
                    rule.identity,
                )
                lanes = labels if horizontal else leaves
                out.extend(_family(table, placed, horizontal, lanes, dimensions, unique))
    _intersections(out)
    return out
