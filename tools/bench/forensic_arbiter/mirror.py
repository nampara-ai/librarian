"""Identify numbered schedules with independent line indices on both margins."""

from itertools import pairwise

from evidence import p


def realign(t, lookup):
    """Use actual independent margin headings when spanning header text
    contaminated the outer cells. A merged number and stub are separable
    only at a recurring margin with an identical opposite row number."""
    cols = sorted(t["columns"], key=lambda c: c["col"])
    if len(cols) < 5:
        return t
    headers = [r for r in t["records"] if r["role"] == "header"]
    if not headers:
        return t
    refs = {i for r in headers for c in r["cells"] for i in c.get("words", []) if i in lookup}
    if not refs:
        return t
    outer = sorted([lookup[i] for i in refs], key=lambda w: w.x)
    a, b = outer[0], outer[-1]
    if (
        a.t != b.t
        or a.t.casefold() not in ("line", "row", "number", "no.", "#")
        or abs(a.y - b.y) > 0.5 * a.em
    ):
        return t
    data = []
    for r in t["records"]:
        if r["role"] == "header":
            continue
        cells = {c["col"]: c for c in r["cells"]}
        left_id, stub_id = cols[0]["col"], cols[1]["col"]
        words = [i for j in (left_id, stub_id) for i in cells.get(j, {}).get("words", [])]
        if not words or any(i not in lookup for i in words):
            return t
        first = lookup[words[0]]
        if first.t.isascii() and first.t.isdigit() and abs(first.x - a.x) < 1.5 * a.em:
            cells[left_id] = dict(col=left_id, words=words[:1])
            cells[stub_id] = dict(col=stub_id, words=words[1:])
        data.append(dict(r, cells=list(cells.values())))
    cells = []
    for k, w in ((0, a), (-1, b)):
        j = cols[k]["col"]
        cells.append(dict(col=j, words=[w.i]))
        cols[k] = dict(cols[k], path=[w.t], header_cells=[[-1, j]])
    return dict(t, columns=cols, records=[dict(row=-1, role="header", cells=cells), *data])


def paired(t, lookup):
    t = realign(t, lookup)
    cols = sorted(t["columns"], key=lambda c: c["col"])
    if len(cols) < 5:
        return None
    a, b = cols[0], cols[-1]
    if not a["path"] or a["path"] != b["path"]:
        return None
    heading = " ".join(a["path"]).strip().casefold()
    if heading not in ("line", "line no.", "line number", "no.", "row", "item", "number", "#"):
        return None
    index = {(r["row"], c["col"]): c for r in t["records"] for c in r["cells"]}
    for side in (a, b):
        if len(side["header_cells"]) != 1:
            return None
        ids = index.get(tuple(side["header_cells"][0]), {}).get("words", [])
        if (
            not ids
            or any(i not in lookup for i in ids)
            or p.text([lookup[i] for i in ids]).casefold() != heading
        ):
            return None
    records = []
    previous = None
    numbers = []
    for r in t["records"]:
        if r["role"] == "header":
            continue
        cells = sorted(r["cells"], key=lambda c: c["col"])
        if len(cells) != len(cols):
            return None
        left, stub, right = cells[0], cells[1], cells[-1]
        start = left.get("words", [])
        end = right.get("words", [])
        detail = cells[2:-1]
        if not any(c.get("words") for c in detail):
            if previous or end:
                return None
            if start:
                previous = (start, stub.get("words", []))
            continue
        if previous:
            if start:
                return None
            start, prefix = previous
            stub = dict(stub, words=prefix + stub.get("words", []))
            previous = None
        if len(start) != 1 or len(end) != 1 or start[0] not in lookup or end[0] not in lookup:
            return None
        word = lookup[start[0]]
        if (
            not word.t.isascii()
            or not word.t.isdigit()
            or len(word.t) > 8
            or word.t != lookup[end[0]].t
        ):
            return None
        numbers.append(int(word.t))
        # The native cell can identify the complete printed stub when
        # its first line and the left row number sit above the amounts.
        records.append(
            dict(r, label_col=stub["col"], cells=[stub, *detail], margins=(start[0], end[0]))
        )
    if previous or len(numbers) < 4 or not all(a < b for a, b in pairwise(numbers)):
        return None
    return dict(t, records=records, columns=cols[1:-1], mirrored=True)


def evidence(t, record, lookup):
    if "margins" not in record:
        return
    start, end = record["margins"]
    t.update(ordinal_word_ids=[start], prefix=lookup[start].t, mirror_word_ids=[end])


def aligned(old, new, lookup):
    """Exclude a previously emitted ordinal only after exact dual citation."""
    ordinals = {i for r in new["rows"] for i in r.get("mirror_word_ids", [])}
    if not ordinals:
        return old
    from copy import deepcopy

    earlier = deepcopy(old)
    for row in earlier["rows"]:
        for j, ids in enumerate(row["word_ids"]):
            if len(ids) == 1 and ids[0] in ordinals and row["values"][j] == lookup[ids[0]].t:
                row["values"][j] = None
    return earlier
