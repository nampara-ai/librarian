"""Verify repeated dates and align split schedules to one annual heading."""

from statistics import median

from evidence import bridge, p


def sections(native, lookup):
    for t in native:
        cols = sorted(t["columns"], key=lambda c: c["col"])
        if len(cols) < 3 or not all(c["path"] for c in cols[1:]):
            yield t
            continue
        # A repeated dated header embedded as a body record separates
        # schedules even when the x positions in both are identical.
        starts = []
        for i, r in enumerate(t["records"]):
            if r["role"] == "header":
                continue
            by = {c["col"]: c for c in r["cells"]}
            dates = [by.get(c["col"], {}).get("text", "") for c in cols[1:]]
            if all(
                d and d == c["path"][-1] and any(p.YEAR.fullmatch(x) for x in d.split())
                for d, c in zip(dates, cols[1:], strict=True)
            ):
                starts.append(i)
        if starts:
            yield dict(t, records=t["records"][: starts[0]])
        else:
            yield t


def annual(page, current, native, ls, which, lookup, stats):
    """Reunite disjoint digit-only islands only below one explicit annual band.

    The native reader can recognize dates and figures without their stubs.
    Independently require repeated withheld financial rows agreeing on the
    same signed words and labels. They supply the second spatial observation.
    """

    def refuse():
        return current, False

    if len(current) < 2 or len(native) < 2 or len(current) > 128:
        return refuse()
    if any(
        t["page"] != t["header_page"]
        or any(t["columns"])
        or set(t["review"]) & {"ambiguous_sign", "reread_values", "reread_support"}
        or t["held_word_ids"]
        for t in current
    ):
        return refuse()
    refs = {
        i
        for t in native
        for r in t["records"]
        for c in r["cells"]
        for i in c.get("words", [])
        if i in lookup
    }
    if not refs:
        return refuse()
    h = min(which[i] for i in refs)
    years = ls[h]
    if (
        not h
        or not 2 <= len(years) <= p.MAX_COLS
        or not all(p.YEAR.fullmatch(w.t) and w.i in refs for w in years)
    ):
        return refuse()
    if not bridge.annual.ANNUAL.search(p.text(ls[h - 1])):
        return refuse()
    if any(len(t["columns"]) != len(years) or not bridge.owned(t) <= refs for t in current):
        return refuse()
    end = max(which[i] for i in refs)
    if end - h > p.MAX_ROWS or end <= h + 1:
        return refuse()
    unit = ls[h + 1]
    if (
        not p.SCALE.search(p.text(unit))
        or not set(p.ids(unit)) <= refs
        or any(c.isdigit() for c in p.text(unit))
    ):
        return refuse()
    if any(t["unit"] and t["unit"] != p.text(unit) for t in current):
        return refuse()
    # Reassemble a vertically displaced label only when every number in
    # the next run belongs to the native schedule. Keep the original IDs.
    lines = ls.copy()
    members = set(refs) | set(p.ids(ls[h - 1]))
    joins = set()
    for i in range(h + 2, end + 1):
        row = ls[i]
        if not set(p.ids(row)) & refs:
            continue
        if any(p.YEAR.fullmatch(w.t) for w in row):
            return refuse()
        if all(w.i in refs for w in row) and i > h + 2:
            above = ls[i - 1]
            if (
                not any(w.i in refs for w in above)
                and above[-1].r < years[0].left
                and not above[-1].t.endswith(":")
                and median(w.y for w in row) - median(w.y for w in above)
                < median(w.em for w in row)
                and not any(w.t.translate(p.NEG) in ("-", "+", "(", ")") for w in above)
            ):
                row = above + row
                lines[i] = row
                joins.add(i)
        parts = bridge.annual.complete(row, years)
        if not parts:
            continue
        label, cells = parts
        if any(w.i not in refs for c in cells for w in c.tokens):
            return refuse()
        members.update(p.ids(label))
    index = which.copy()
    for i in joins:
        index.update({w.i: i for w in ls[i - 1]})
    group = dict(element=native[0]["element"], records=[dict(cells=[dict(words=sorted(members))])])
    table = bridge.annual.proposal(page, group, lines, index)
    if not table:
        return refuse()
    table["unit"] = p.text(unit)
    table["context_word_ids"].extend(p.ids(unit))
    table["review"] = [v for v in table["review"] if v != "native_membership"] + [
        "native_amount_membership",
        "rejoined_fragments",
        "context_review",
    ]
    for row in table["rows"]:
        row["joined_stub"] = row["physical_line"] in joins
    table["reconstruction"].update(method="annual_islands", elements=[n["element"] for n in native])
    table["prior_fragments"] = [
        dict(
            id=t["id"],
            title=t["title"],
            unit=t["unit"],
            context_word_ids=t["context_word_ids"],
            review=t["review"],
        )
        for t in current
    ]
    bridge.defense.guard([table], ls, stats)

    def facts(t):
        return {
            (tuple(ii), v, style, j, tuple(r["label_word_ids"]))
            for r in t["rows"]
            for j, (v, ii, style) in enumerate(
                zip(r["values"], r["word_ids"], r["formats"], strict=True)
            )
            if v is not None
        }

    verified = facts(table)
    if any(not facts(t) <= verified for t in current):
        return refuse()
    stats["annual_islands"] += 1
    return [table], True


def separate(table, which, lookup):
    """Split a fused record only with equal independent lines in every field."""
    records = []
    for r in table["records"]:
        cells = r["cells"]
        if r["role"] == "header" or not cells or r["label_col"] is None or r["figures"]:
            records.append(r)
            continue
        lines = [{which[i] for i in c.get("words", []) if i in which} for c in cells]
        if len(lines[0]) != 2 or not all(s == lines[0] for s in lines):
            records.append(r)
            continue
        split = []
        for n in sorted(lines[0]):
            new = []
            for c in cells:
                ids = [i for i in c["words"] if which[i] == n]
                text = p.text([lookup[i] for i in ids])
                new.append(dict(c, words=ids, text=text))
            split.append(dict(r, cells=new))
        records.extend(split)
    return dict(table, records=records)
