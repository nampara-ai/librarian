"""Recover comparative schedules from repeated right edges and explicit fiscal periods.

A native table supplies membership even when its logical rows collapse.
Require all period lanes to be visibly occupied, with numerals or printed
absence markers. Currency prefixes take part in the source evidence.
"""

import re
from itertools import pairwise
from statistics import median

import physical as p

ANNUAL = re.compile(r"\b(?:fiscal\s+)?years?\s+(?:ended|ending)\b", re.I)


def header(ls, lines, refs):
    candidates = []
    for i in lines:
        row = ls[i]
        years = [w for w in row if p.YEAR.fullmatch(w.t)]
        if len(years) < 2:
            continue
        if len(years) > p.MAX_COLS or row[-len(years) :] != years or not set(p.ids(row)) <= refs:
            return None
        dates = [int(w.t[:4]) for w in years]
        if not (all(a < b for a, b in pairwise(dates)) or all(a > b for a, b in pairwise(dates))):
            return None
        em = median(w.em for w in years)
        pitch = min(b.x - a.x for a, b in pairwise(years))
        if pitch < 3 * em:
            return None
        stub = row[: -len(years)]
        parent = []
        if i:
            prev = ls[i - 1]
            if years[0].y - prev[0].y < 3 * em and prev[-1].r >= years[0].left:
                if not ANNUAL.search(p.text(prev)) or len(p.fragments(prev, em)) != 1:
                    return None
                if not set(p.ids(prev)) <= refs or any(p.YEAR.fullmatch(w.t) for w in prev):
                    return None
                parent = prev
        if not parent and not ANNUAL.search(p.text(stub)):
            continue
        candidates.append((i, years, parent, stub))
    return candidates[0] if len(candidates) == 1 else None


def complete(row, years):
    """Accept one intact printed core per lane. Never absorb detached signs."""
    index = len(row)
    amounts = []
    for _ in years:
        if not index:
            return None
        index -= 1
        core = row[index]
        pair = p.parse(core.t)
        if not pair or core.t.translate(p.NEG) in ("-", "+"):
            return None
        tokens = [core]
        if index and row[index - 1].t in p.CURRENCY and len(row[index - 1].t) == 1:
            index -= 1
            tokens.insert(0, row[index])
            pair = p.parse("".join(w.t for w in tokens))
            if not pair:
                return None
        amounts.append(p.Entry(tokens, *pair))
    label = row[:index]
    if not any(any(c.isalpha() for c in w.t) for w in label):
        return None
    if label[-1].t.translate(p.NEG) in ("+", "-", "(", ")", *p.CURRENCY) or p.parse(
        label[-1].t
    ) == (None, None):
        return None
    amounts.reverse()
    if amounts[0].left - label[-1].r < years[0].em / 2:
        return None
    return label, amounts


def proposal(page, native, ls, which):
    refs = {k for r in native["records"] for c in r["cells"] for k in c.get("words", [])}
    lines = sorted({which[k] for k in refs if k in which})
    if any(len(ls[n]) > 256 for n in lines):
        return None
    found = header(ls, lines, refs)
    if not found:
        return None
    head, years, parent, stub = found
    em = median(w.em for w in years)
    pitch = min(b.x - a.x for a, b in pairwise(years))
    held = []
    samples = []
    last = years[0].y
    for n in lines:
        if n <= head:
            continue
        row = ls[n]
        if row[0].y - last > 8 * em:
            break
        if not set(p.ids(row)) <= refs:
            held.append(p.ids(row))
            continue
        parts = complete(row, years)
        if parts:
            label, cells = parts
            if all(
                abs(a.tokens[-1].x - y.x) < pitch / 2 for a, y in zip(cells, years, strict=True)
            ):
                samples.append((n, label, cells))
                last = row[0].y
                continue
        if any(w.x > years[0].x - pitch / 2 and any(c.isdecimal() for c in w.t) for w in row):
            held.append(p.ids(row))
    if len(samples) < 3:
        return None
    cols = list(zip(*(s[2] for s in samples), strict=True))
    if any(sum(c.amount is not None for c in col) < 3 for col in cols):
        return None
    rights = [median(c.r for c in col if c.amount is not None) for col in cols]
    valid = []
    for n, label, cells in samples:
        if any(abs(a.r - b) > max(a.tokens[-1].em, em) for a, b in zip(cells, rights, strict=True)):
            held.append(p.ids(ls[n]))
            continue
        valid.append((n, label, cells))
    if len(valid) < 3:
        return None
    # A common vertical whitespace channel must separate every pair,
    # including optional currency prefixes and parenthesized negatives.
    body = list(zip(*(s[2] for s in valid), strict=True))
    if any(sum(c.amount is not None for c in col) < 3 for col in body):
        return None
    edges = []
    end = max(label[-1].r for _, label, _ in valid)
    for col, y in zip(body, years, strict=True):
        start = min(y.left, min(c.left for c in col))
        if end >= start:
            return None
        edges.append((end + start) / 2)
        end = max(y.r, max(c.r for c in col))
    edges.append(end + em / 2)
    rows = []
    rails = [r for r in page["rules"] if r["h"] > r["w"]]
    if len(rails) * len(valid) * len(years) > 2_000_000:
        return None
    suffix = []
    for n, label, cells in valid:
        if any(
            c.left < r["x"] < c.r and r["y"] < c.tokens[-1].y < r["y"] + r["h"]
            for r in rails
            for c in cells
        ):
            return None
        suffix.extend(
            p.ids(c.tokens)
            for c in cells
            if c.amount and c.tokens[-1].t.translate(p.NEG).endswith(("-", "+"))
        )
        rows.append(
            dict(
                label=p.text(label),
                prefix="",
                ordinal_word_ids=[],
                joined_stub=False,
                bounded=False,
                label_word_ids=p.ids(label),
                physical_line=n,
                edges=edges,
                values=[c.amount for c in cells],
                formats=[c.style for c in cells],
                word_ids=[p.ids(c.tokens) for c in cells],
            )
        )
    title, unit, context = p.context(ls, head - bool(parent))
    if stub and p.SCALE.search(p.text(stub)):
        unit = " | ".join(filter(None, [unit, p.text(stub)]))
        context.extend(p.ids(stub))
    review = ["experimental", "inferred_edges", "native_membership"]
    if held:
        review.append("unassigned_operand")
    if suffix:
        review.append("trailing_sign")
    return dict(
        page=page["number"],
        title=title,
        unit=unit,
        context_word_ids=context,
        rows=rows,
        positions=[w.x for w in years],
        header_page=page["number"],
        review=review,
        columns=[([p.text(parent)] if parent else []) + [w.t] for w in years],
        header_word_ids=[([p.ids(parent)] if parent else []) + [[w.i]] for w in years],
        held_word_ids=held,
        suffix_sign_ids=suffix,
        reconstruction=dict(method="annual_edges", element=native["element"], bars=[]),
    )


def currency_fill(prior, current):
    """Recover previously held currency cells under exactly the same heading.

    Require the same physical year words, page, row, currency and an
    identical existing amount on the same line. Preserve the complete
    prior context and append evidence of competing context for review.
    """
    if prior["page"] != current["page"] or prior["header_page"] != current["header_page"]:
        return None

    def year_ids(t):
        return [
            levels[-1] if levels and p.YEAR.fullmatch(path[-1]) else None
            for path, levels in zip(t["columns"], t["header_word_ids"], strict=True)
        ]

    old_years = year_ids(prior)
    if not all(old_years) or old_years != year_ids(current):
        return None
    if prior["unit"] and current["unit"] and prior["unit"] != current["unit"]:
        return None
    context_disagreement = any(
        prior[k] != current[k] for k in ("title", "unit", "context_word_ids", "header_word_ids")
    )
    if "reconstruction" in prior or "unassigned_operand" not in prior["review"]:
        return None
    held = {tuple(ii) for ii in prior["held_word_ids"]}
    by_label = {tuple(r["label_word_ids"]): r for r in current["rows"]}
    by_end = {r["label_word_ids"][-1]: r for r in current["rows"]}
    added = set()
    rows = []

    def populated(r):
        return {
            (j, v, style, tuple(ii))
            for j, (v, style, ii) in enumerate(
                zip(r["values"], r["formats"], r["word_ids"], strict=True)
            )
            if ii
        }

    for old in prior["rows"]:
        new = by_label.get(tuple(old["label_word_ids"]))
        # The existing reader may join a printed section caption to the
        # stub. Keep that label and prefix byte-for-byte. Require the
        # entire on-baseline label as an ordered suffix before borrowing.
        if not new and old["label_word_ids"]:
            item = by_end.get(old["label_word_ids"][-1])
            if (
                item
                and old["label_word_ids"][-len(item["label_word_ids"]) :] == item["label_word_ids"]
            ):
                new = item
        before = populated(old)
        after = populated(new) if new else set()
        if not before or not before < after:
            rows.append(old)
            continue
        currency = {
            style for _, v, style, _ in before if v is not None and style and style in p.CURRENCY
        }
        if len(currency) != 1 or any(
            v is None or style not in currency or ii not in held or len(ii) != 2
            for _, v, style, ii in after - before
        ):
            rows.append(old)
            continue
        added.update(ii for _, _, _, ii in after - before)
        rows.append(
            dict(
                old,
                values=new["values"],
                formats=new["formats"],
                word_ids=new["word_ids"],
                restored_currency=True,
            )
        )
    if not added:
        return None
    return dict(
        prior,
        rows=rows,
        held_word_ids=[a for a in prior["held_word_ids"] if tuple(a) not in added],
        review=list(
            dict.fromkeys(
                prior["review"]
                + ["currency_recovered", "inferred_edges"]
                + (["context_review"] if context_disagreement else [])
                + (["trailing_sign"] if current["suffix_sign_ids"] else [])
            )
        ),
        suffix_sign_ids=prior["suffix_sign_ids"]
        + [ii for ii in current["suffix_sign_ids"] if tuple(ii) in added],
        reconstruction=dict(
            method="annual_currency",
            element=current["reconstruction"]["element"],
            bars=[],
        ),
        restored_word_ids=sorted(map(list, added)),
        candidate_context_word_ids=current["context_word_ids"],
        candidate_header_word_ids=current["header_word_ids"],
    )


def recover(page, tables, ls, which, prior):
    """Pass this iterator to the same overlap and retention gate as other proposals."""
    for native in tables:
        candidate = proposal(page, native, ls, which)
        if not candidate:
            continue
        for previous in prior:
            supplement = currency_fill(previous, candidate)
            if supplement:
                yield supplement
        yield candidate
