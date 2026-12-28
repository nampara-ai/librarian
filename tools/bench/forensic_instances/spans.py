"""Check unruled header assignments against the full printed text lines."""

from copy import deepcopy
from itertools import pairwise
from statistics import median

from evidence import bridge, p


def centered(page, t):
    """A centered partition needs a complete baseline and unique span widths."""
    n = len(t["columns"])
    if (
        page["rules"]
        or page["number"] != t["header_page"]
        or not 3 <= n <= p.MAX_COLS
        or len(t["positions"]) != n
        or "election" in t
        or not all(t["header_word_ids"])
        or len(page["words"]) > p.MAX_WORDS
    ):
        return None
    ls, which = bridge.geometry.row_index(page)
    lookup = {w.i: w for row in ls for w in row}
    paths = t["header_word_ids"]
    leaves = [g[-1] for g in paths]
    tiers = {which[i] for leaf in leaves for i in leaf}
    if len(tiers) != 1:
        return None
    lower = tiers.pop()
    line = ls[lower]
    # Repeated leaf labels need parent disambiguation. Reproduce every
    # printed word on the leaf baseline in its natural order.
    groups = p.fragments(line, median(w.em for w in line))
    if [p.ids(g) for g in groups] != leaves or len({p.text(g) for g in groups}) == n:
        return None
    xs = [(g[0].left + g[-1].r) / 2 for g in groups]
    pitch = min(b - a for a, b in pairwise(xs))
    if pitch < 3 * median(w.em for w in line):
        return None
    if any(abs(x - y) > 0.3 * pitch for x, y in zip(xs, t["positions"], strict=True)):
        return None

    # A single left stub title can sit vertically centered between levels.
    upper = lower - 1
    if upper > 0 and ls[upper][-1].r < xs[0] - pitch / 2:
        upper -= 1
    if upper < 0:
        return None
    line = ls[upper]
    parents = p.fragments(line, median(w.em for w in line))
    if not 2 <= len(parents) < n or line[0].left < xs[0] - pitch / 2:
        return None
    spans = bridge.hierarchy.partition(parents, xs)
    if not spans:
        return None
    # A discarded top level must be an accidental suffix of a single
    # continuous caption starting in the stub margin. Preserve that text
    # as context. Never discard a separate, indented level.
    earlier = [path[:-1] for path in paths]
    extras = [
        (j, g)
        for j, levels in enumerate(earlier)
        for g in levels
        if any(which[i] != upper for i in g)
    ]
    result = deepcopy(t)
    if extras:
        if len(extras) != 1 or not earlier[0] or extras[0] != (0, earlier[0][0]) or not upper:
            return None
        caption = ls[upper - 1]
        suffix = extras[0][1]
        if (
            caption[0].left >= xs[0] - pitch
            or len(caption) <= len(suffix)
            or p.ids(caption[-len(suffix) :]) != suffix
            or len(p.fragments(caption, median(w.em for w in caption))) != 1
        ):
            return None
        title, unit, context = p.context(ls, upper)
        if not set(t["context_word_ids"] + p.ids(caption)) <= set(context) or unit != t["unit"]:
            return None
        result.update(title=title, context_word_ids=context)
        earlier[0] = earlier[0][1:]
    if any(len(level) > 1 for level in earlier):
        return None

    new = []
    for words, (first, end) in zip(parents, spans, strict=True):
        ids = p.ids(words)
        # Existing assignments must corroborate every parent and may
        # only name that parent in the proposed interval.
        if not any(ids in earlier[j] for j in range(first, end)):
            return None
        for j in range(first, end):
            if earlier[j] and earlier[j][0] != ids:
                return None
            new.append([ids, leaves[j]])
    if paths == new:
        return None
    labels = [[p.text([lookup[i] for i in g]) for g in path] for path in new]
    if len({tuple(map(bridge.reader.norm, path)) for path in labels}) != n:
        return None

    result.update(columns=labels, header_word_ids=new, prior_span_word_ids=paths)
    result["review"] = [v for v in result["review"] if v != "repeated_heading"] + ["centered_spans"]
    return result


def adjust(doc, report, stats):
    if len(doc["pages"]) != 1 or report["limits"]:
        return report
    tables = report["tables"] + report["withheld"]
    if len(tables) != 1:
        return report
    proposal = centered(doc["pages"][0], tables[0])
    if proposal is None:
        return report
    out = bridge.reader.project(doc, complete_paths=True, extract=lambda _: ([proposal], None))
    out.update({k: report[k] for k in ("source_blake3", "layout_blake3", "mode")})
    bridge.reader.verified(doc, out)
    stats["centered_spans"] += 1
    return out
