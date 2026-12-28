"""Choose a single, source-auditable account grid without reference data."""

from collections import defaultdict
from decimal import Decimal
from itertools import pairwise

import continuity
import folio
import fragments
import mirror
import recheck
import ruled
import strips
from evidence import boxes, bridge, p, period_paths, positions
from safety import check_rows, marker_proof, prior_holds

reader = bridge.reader


def centered(record, stub, values, body, which, ls, lookup):
    # A wrapped two-line label may straddle a single centered row of
    # figures. Require ownership of the entire rectangle and both stub
    # baselines. Currency and parentheses may never leak from a neighbor.
    from statistics import median

    label = [lookup[i] for i in stub]
    em = median(w.em for w in body)
    y = median(w.y for w in body)
    if max(w.y for w in body) - min(w.y for w in body) > 0.6 * em:
        return None
    if min(w.y for w in label) >= y or max(w.y for w in label) <= y:
        return None
    if max(abs(w.y - y) for w in label) > em or max(w.r for w in label) >= min(
        w.left for w in body
    ):
        return None
    if not any(c.isalpha() for w in label for c in w.t) or any(w.t.endswith(":") for w in label):
        return None
    lines = {which[w.i] for w in label + body}
    if max(lines) - min(lines) > 2:
        return None
    observed = [w for i in range(min(lines), max(lines) + 1) for w in ls[i]]
    if set(p.ids(observed)) != set(p.ids(label + body)):
        return None
    if p.ids(sorted(body, key=lambda w: w.left)) != p.ids(body):
        return None
    if any(w.t.translate(p.NEG) in ("-", "+", "(", ")", *p.CURRENCY) for w in label):
        return None
    return max(lines), label, values, record


def decode(record, cols, lookup, which, ls):
    """Re-lex atoms. Never create a sign from a numerical expectation."""
    cells = {c["col"]: c for c in record["cells"]}
    stub = cells.get(record["label_col"], {}).get("words", [])
    if not stub or any(i not in lookup for i in stub):
        return None
    if not all(k in cells for k in cols):
        return None
    values = []
    lines = set()
    declared = {f["col"]: f for f in record["figures"]}
    for j in cols:
        ids = cells[j].get("words", [])
        if not ids:
            if j in declared or cells[j]["text"].strip():
                return None
            values.append(None)
            continue
        if len(ids) > 2 or any(i not in lookup for i in ids):
            return None
        marks = [lookup[i] for i in ids]
        raw = "".join(w.t for w in marks)
        if len(ids) == 2 and marks[0].t not in p.CURRENCY:
            return None
        if raw.translate(p.NEG) == "+":
            return None
        parsed = p.parse(raw)
        # Preserve an explicitly currency-labelled empty slot without
        # converting the printed dash to a number.
        if len(marks) == 2 and marks[1].t in ("\u2013", "\u2014"):
            parsed = (None, None)
        if len(marks) == 1 and raw in ("(D)", "(S)", "(NA)"):
            parsed = (None, None)
        if not parsed:
            return None
        value, fmt = parsed
        if j in declared and (value is None or Decimal(value) != Decimal(declared[j]["decimal"])):
            return None
        lines.update(which[i] for i in ids)
        values.append(p.Entry(marks, value, fmt))
    if not any(v and v.amount is not None for v in values):
        return None
    body = [w for v in values if v for w in v.tokens]
    if len(lines) != 1:
        return centered(record, stub, values, body, which, ls, lookup)
    line = lines.pop()
    # No additional number, punctuation or mark can sit in the interval
    # and escape because the native path assigned it to a different cell.
    baseline = [w for w in ls[line] if w.i not in record.get("margins", ())]
    actual = [w for w in baseline if w.x >= body[0].x]
    if p.ids(actual) != p.ids(body):
        return None
    on = [w for w in baseline if w.i in stub]
    if any(w.i not in stub and w.i not in p.ids(body) for w in baseline):
        return None
    # Leader dots commonly have a lower baseline than letters.
    stub = [i for i in stub if which[i] <= line or any(c != "." for c in lookup[i].t)]
    if not on or on[-1].r >= body[0].left:
        return None
    if any(w.x > on[-1].x and w.x < body[0].x for w in baseline):
        return None
    if on[-1].t.translate(p.NEG) in ("-", "+", "(", ")", *p.CURRENCY):
        return None
    if any(which[k] > line for k in stub):
        # A following section caption may have leaked into this row.
        # Only use the aligned stub if the financial reader corroborates it.
        later = [lookup[i] for i in stub if which[i] > line]
        if not p.text(later).rstrip().endswith(":"):
            return None
        stub = [i for i in stub if which[i] <= line]
    label = [lookup[i] for i in stub]
    if not any(ch.isalpha() for w in label for ch in w.t):
        return None
    if any(w.x >= body[0].x or line - which[w.i] > 2 for w in label):
        return None
    return line, label, values, record


def proposal(page, t, ls, which, lookup, stats):
    paired = mirror.paired(t, lookup)
    if paired:
        t = paired
    records = [r for r in t["records"] if r["role"] != "header" and r["label_col"] is not None]
    if not 3 <= len(records) <= p.MAX_ROWS:
        return None
    stubs = {r["label_col"] for r in records}
    if len(stubs) != 1:
        return None
    left = stubs.pop()
    cols = sorted(c["col"] for c in t["columns"] if c["col"] > left)
    if not 2 <= len(cols) <= p.MAX_COLS or any(b != a + 1 for a, b in pairwise(cols)):
        return None
    candidates = []
    omissions = []
    for r in records:
        row = decode(r, cols, lookup, which, ls)
        if not row:
            omissions.append([i for c in r["cells"] for i in c.get("words", [])])
        else:
            candidates.append(row)
    if len(candidates) < 3 or len(omissions) > len(candidates):
        return None
    if not all(a[0] < b[0] for a, b in pairwise(candidates)):
        return None
    fitted = positions(candidates, len(cols))
    if not fitted:
        return None
    xs, extents = fitted
    first = min(
        [candidates[0][0]]
        + [which[i] for c in records[0]["cells"] for i in c.get("words", []) if i in which]
    )
    printed = boxes(page, ls, first, candidates, cols, xs)
    dated = (
        period_paths(t, cols, lookup, which, xs, first)
        if not paired and t["header_source"] == "layout"
        else None
    )
    paths = printed or dated
    if not paths:
        return None
    mode = "grid" if printed else "dates"
    identifiers = [[p.ids(group) for group in path] for path in paths]
    columns = [[p.text(group) for group in path] for path in paths]
    if len(set(tuple(map(reader.norm, c)) for c in columns)) != len(cols):
        return None
    # Every candidate is strictly bounded by its independently occupied
    # lane. Reject any surviving printed divider running through its tokens.
    dividers = bridge.rulings.rail_index(page)
    if len(candidates) * len(cols) * len(dividers) > 2_000_000:
        return None
    proof = marker_proof(candidates, cols)
    if not check_rows(candidates, xs, extents, lookup, dividers, proof):
        return None
    rows = []
    for n, label, values, rec in candidates:
        for v in values:
            if v and any(v.left < x < v.r and a < v.tokens[-1].y < b for x, a, b in dividers):
                return None
        original = next(c for c in rec["cells"] if c["col"] == left)
        rows.append(
            dict(
                native_row=rec["row"],
                physical_line=n,
                label=p.text(label),
                label_word_ids=p.ids(label),
                ordinal_word_ids=[],
                prefix="",
                bounded=bool(printed),
                joined_stub=any(which[w.i] != n for w in label),
                trimmed_following_caption=any(
                    which[i] > n and any(c != "." for c in lookup[i].t) for i in original["words"]
                ),
                word_ids=[p.ids(v.tokens) if v else [] for v in values],
                values=[v.amount if v else None for v in values],
                formats=[v.style if v else None for v in values],
            )
        )
        mirror.evidence(rows[-1], rec, lookup)
        rows[-1]["unjoined_label_word_ids"] = [
            i for i in original["words"] if i not in rows[-1]["label_word_ids"]
        ]
    head = min(which[i] for group in identifiers for level in group for i in level)
    title, unit, context = p.context(ls, head)
    if p.SCALE.search(p.text(ls[head])) and not unit:
        unit = p.text(ls[head])
        context.extend(p.ids(ls[head]))
    table = dict(
        page=page["number"],
        header_page=page["number"],
        title=title,
        unit=unit,
        context_word_ids=context,
        positions=xs,
        columns=columns,
        header_word_ids=identifiers,
        rows=rows,
        held_word_ids=omissions,
        suffix_sign_ids=[],
        review=["experimental", "arbitrated", *t["review"]],
        election=dict(route=mode, element=t["element"], occupied=extents, marker_ids=sorted(proof)),
    )
    if omissions or t["review"]:
        table["review"].append("unassigned_operand")
    bridge.defense.guard([table], ls, stats)
    return table


def atoms(t, lookup):
    """Index by original digit word, independently of row or heading text."""
    out = {}
    for row in t["rows"]:
        for col, (v, ids, style) in enumerate(
            zip(row["values"], row["word_ids"], row["formats"], strict=True)
        ):
            if v is None:
                continue
            core = tuple(i for i in ids if any(ch.isdecimal() for ch in lookup[i].t))
            if not core or core in out:
                raise ValueError("Duplicate amount inside table")
            out[core] = (v, tuple(ids), style, row, col)
    return out


def compatible(old, new, lookup, which, hidden):
    """Certify retention of signed evidence before any displacement."""
    old = mirror.aligned(old, new, lookup)
    prior = atoms(old, lookup)
    after = atoms(new, lookup)
    if not prior or not prior.keys() <= after.keys():
        return "incomplete"
    if prior_holds(old, new, lookup) & bridge.owned(new):
        return "prior_hold"
    prior_rows = {id(after[key][3]) for key in prior}
    if any(row["trimmed_following_caption"] and id(row) not in prior_rows for row in new["rows"]):
        return "uncertain_caption"
    expanded = 0
    for k, (v, ids, style, row, j) in prior.items():
        fresh, ii, fmt, other, q = after[k]
        if (fresh, ii, fmt) != (v, ids, style):
            return "signed_conflict"
        if len(old["columns"]) == len(new["columns"]) and j != q:
            return "column_conflict"
        # A prior explicit year cannot silently change.
        if not hidden:
            years = {
                w
                for group in old["header_word_ids"][j]
                for w in group
                if p.YEAR.fullmatch(lookup[w].t)
            }
            actual = {
                w
                for group in new["header_word_ids"][q]
                for w in group
                if p.YEAR.fullmatch(lookup[w].t)
            }
            if years and not years <= actual:
                return "period_conflict"
        left, right = row["label_word_ids"], other["label_word_ids"]
        # A raised terminal footnote is retained verbatim. Require the
        # same adjacent label words before comparing continuation lines.
        if left != right and other.get("mirror_word_ids") and len(right) > 1:
            tail, neighbor = lookup[right[-1]], lookup[right[-2]]
            if (
                tail.i not in left
                and tail.t.isdigit()
                and tail.em < 0.8 * neighbor.em
                and tail.y < neighbor.y
            ):
                right = right[:-1]
        if left != right:
            # Only reconcile a longer prefix supported by the adjacent
            # physical lines. Reject unrelated or conflicting stubs.
            if other["trimmed_following_caption"]:
                return "uncertain_caption"
            short, long = sorted((left, right), key=len)
            if not short or long[-len(short) :] != short:
                return "stub_conflict"
            prefix = long[: -len(short)]
            if not prefix or any(which[i] >= other["physical_line"] for i in prefix):
                return "stub_conflict"
            heading = lookup[prefix[-1]].t.endswith(":")
            if (long == left) != heading:
                return "uncertain_prefix"
            expanded += 1
        if row["prefix"] and other["prefix"] and row["prefix"] != other["prefix"]:
            return "ordinal_conflict"
        if row["prefix"]:
            other["prefix"] = row["prefix"]
            other["ordinal_word_ids"] = row["ordinal_word_ids"]
    if old["header_page"] != new["page"]:
        return "carried"
    if (
        len(after) == len(prior)
        and not hidden
        and not expanded
        and new["election"]["route"] == "dates"
    ):
        return "unchanged"
    return None


def choose(page, base, native, stats):
    if (
        not (base or native)
        or len(page["words"]) > p.MAX_WORDS
        or len(page["rules"]) > p.MAX_WORDS
        or len(native) > 128
    ):
        return base, False
    ls, which = bridge.geometry.row_index(page)
    lookup = {w.i: w for row in ls for w in row}
    current = base[:]
    changed = False
    for idx, earlier in enumerate(current):
        recovered = folio.recover(page, earlier, ls, which, lookup)
        if recovered:
            current[idx] = recovered
            stats["margin_sequence"] += 1
            changed = True
    for n in fragments.sections(native, lookup):
        n = fragments.separate(n, which, lookup)
        item = proposal(page, n, ls, which, lookup, stats)
        if not item:
            continue
        claimset = bridge.owned(item)
        if not claimset:
            continue
        overlap = [i for i, o in enumerate(current) if bridge.owned(o) & claimset]
        if len(overlap) > 1 or any("election" in current[i] for i in overlap):
            stats["overlap"] += 1
            continue
        if overlap:
            k = overlap[0]
            old = current[k]
            if old["header_page"] != page["number"]:
                continue
            hidden = bool({"incomplete_heading", "repeated_heading"} & set(old["review"]))
            reason = compatible(old, item, lookup, which, hidden)
            if reason:
                stats[reason] += 1
                continue
            # Do not overwrite a previously established unit or title.
            for key in ["title", "unit", "context_word_ids"]:
                item[key] = old[key]
            item["review"] += [
                v for v in old["review"] if v not in ("incomplete_heading", "repeated_heading")
            ]
            item["held_word_ids"].extend(old["held_word_ids"])
            item["review"] = list(dict.fromkeys(item["review"]))
            item["election"]["previous_id"] = old["id"]
            if hidden:
                item["review"].append("recovered_heading")
            current[k] = item
        else:
            if any(r["trimmed_following_caption"] for r in item["rows"]):
                continue
            current.append(item)
        changed = True
        stats[item["election"]["route"]] += 1
    current, restored = fragments.annual(page, current, native, ls, which, lookup, stats)
    if len(current) == 1:
        verified = continuity.annual(
            current[0], ls, which, lookup, bridge.rulings.rail_index(page), stats, page["rules"]
        )
        if verified:
            current = [verified]
            changed = True
    if len(current) == 1 and "election" not in current[0]:
        grid = ruled.recover(page, current[0], ls, which, lookup)
        if grid:
            stats["numbered_schedule"] += 1
            return [grid], True
    return current, changed or restored


def decide(doc, native, base, stats):
    bypage = defaultdict(list)
    for t in native["tables"]:
        bypage[t["page"]].append(t)
    originals = defaultdict(list)
    for t in base["tables"] + base["withheld"]:
        originals[t["page"]].append(t)
    errors = dict(base["limits"])
    new = {}
    modified = False
    for page in doc["pages"]:
        i = page["number"]
        if i in errors:
            continue
        new[i], changed = choose(page, originals[i], bypage[i], stats)
        modified |= changed
        new[i], adjusted = recheck.audit(page, new[i], stats)
        modified |= adjusted
        new[i], checked = strips.audit(page, new[i], stats)
        modified |= checked
    if not modified:
        return base
    # Preserve the input artifact for independent comparison. Recompute
    # arithmetic and cross-page checks on the elected rows.
    from copy import deepcopy

    def extract(page):
        i = page["number"]
        return deepcopy(new.get(i, [])), errors.get(i)

    return reader.project(doc, complete_paths=True, extract=extract)
