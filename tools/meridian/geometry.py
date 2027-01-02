"""Visible word geometry for horizontal, left-to-right pages.

All tolerances use page units, median glyph height or distance between anchors.
No file names, text layers or reference outputs are consulted.
Semantic records reference source words. Blocks own each input word once.
"""

import re
from dataclasses import dataclass, field
from itertools import pairwise
from math import ceil, isfinite
from statistics import median

_AMOUNT = re.compile(r"([+-]?)[£€¥$]?((?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?)(%?)")


def _amount(text):
    """Retain decimal precision and percent scale. Abstain on ambiguous syntax."""
    text = text.replace("−", "-")
    credit = text.startswith("(") and text.endswith(")")
    m = _AMOUNT.fullmatch(text[1:-1] if credit else text)
    if not m or (credit and m[1]):
        return None
    return ("-" if credit or m[1] == "-" else "") + m[2].replace(",", "")


@dataclass(frozen=True, slots=True)
class _Word:
    id: int
    text: str
    box: tuple[float, float, float, float]
    x: float = field(init=False)
    y: float = field(init=False)
    h: float = field(init=False)
    value: str | None = field(init=False)

    def __post_init__(self):
        a, b, c, d = self.box
        if any(not isfinite(z) for z in self.box) or a > c or b > d:
            raise ValueError("expected finite ordered word boxes")
        object.__setattr__(self, "x", (a + c) / 2)
        object.__setattr__(self, "y", (b + d) / 2)
        object.__setattr__(self, "h", max(1e-6, d - b))
        object.__setattr__(self, "value", _amount(self.text))


def _box(ws):
    return [op(w.box[i] for w in ws) for i, op in enumerate((min, min, max, max))]


def _record(ws):
    return dict(
        text=" ".join(w.text for w in ws), word_ids=[w.id for w in ws], box=_box(ws) if ws else None
    )


def _by_y(words):
    rows = []
    ref = None
    for w in sorted(words, key=lambda w: (w.y, w.x, w.id)):
        if ref is None or w.y - ref.y > 0.50 * max(w.h, ref.h):
            rows.append([])
            ref = w
        rows[-1].append(w)
    for row in rows:
        row.sort(key=lambda w: w.x)
    return rows


def _runs(row, gap):
    groups = []
    for w in row:
        if not groups or w.box[0] > groups[-1][-1].box[2] + gap:
            groups.append([])
        groups[-1].append(w)
    return groups


def _fit(samples):
    """Fit value = a * page_y + b. Report the worst residual in printed units."""
    ys, vs = zip(*samples, strict=True)
    y, v = sum(ys) / len(ys), sum(vs) / len(vs)
    variance = sum((a - y) ** 2 for a in ys)
    if not variance or not isfinite(v) or min(vs) == max(vs):
        return None
    a = sum((i - y) * (j - v) for i, j in samples) / variance
    b = v - a * y
    error = max(abs(a * i + b - j) for i, j in samples)
    if a >= 0 or not error <= 0.08 * (max(vs) - min(vs)):
        return None
    return dict(slope=a, intercept=b, max_abs_error=error, support=len(ys))


def _mark(image, sx, sy, tick, label):
    """Locate a compact, filled mark below a printed label. Stay in visible pixels."""
    import numpy as np

    h, x, y = label.h, tick.x, label.box[3]
    x0, y0 = max(0, round((x - h) * sx)), max(0, round((y + 0.1 * h) * sy))
    x1, y1 = min(image.width, round((x + h) * sx)), min(image.height, round((y + 3 * h) * sy))
    if min(x1 - x0, y1 - y0) < 5:
        return None
    patch = image.crop((x0, y0, x1, y1)).convert("RGB")
    # Bound the cost even on oversized labels and high-resolution scans.
    patch.thumbnail((96, 144))
    rgb = np.asarray(patch, dtype=np.float32)
    py, px = patch.height, patch.width
    fg = np.max(abs(rgb - np.median(rgb, axis=(0, 1))), axis=2) > 60
    counts = fg[:, px // 4 : 3 * px // 4].sum(axis=1)
    hot = np.flatnonzero(counts >= 0.22 * px)
    if not len(hot):
        return None
    runs = np.split(hot, np.flatnonzero(np.diff(hot) > 1) + 1)
    run = max(runs, key=len)
    if not 0.1 * py <= len(run) <= 0.53 * py:
        return None
    return (y0 + (float(run.mean()) + 0.5) * (y1 - y0) / py) / sy


def _scale_note(rows, box, h):
    """Record a standalone printed scale. Keep numbers as printed."""
    scales = {"thousand": 3, "million": 6, "billion": 9, "trillion": 12}
    matches = []
    for row in rows:
        if not box[1] - 12 * h < row[0].y < box[1]:
            continue
        for group in _runs(row, 1.75 * h):
            if not box[0] <= group[0].x <= box[2]:
                continue
            record = _record(group)
            match = re.fullmatch(
                r"\(?\s*in\s+(thousand|million|billion|trillion)s?\s*\)?",
                record["text"],
                re.IGNORECASE,
            )
            if match:
                matches.append(dict(**record, multiplier=10 ** scales[match[1].lower()]))
    return matches[0] if len(matches) == 1 else None


def _charts(rows, width, height, image, claimed, candidates):
    numerics = [w for row in rows for w in row if w.value is not None]
    for row in reversed(rows):
        if len(row) < 3 or any(w.value is None or "%" in w.text or w.id in claimed for w in row):
            continue
        dxs = [b.x - a.x for a, b in pairwise(row)]
        dx = median(dxs)
        h = median(w.h for w in row)
        if dx < 2.5 * h or any(abs(dx - s) > 0.2 * dx for s in dxs):
            continue
        # Restrict to unambiguous numeric abscissas and one data series.
        ticks = [float(w.value) for w in row]
        if not all(b > a for a, b in pairwise(ticks)):
            continue
        levels, intervals = [[] for _ in row], [[] for _ in row[:-1]]
        for w in numerics:
            if w.id in claimed or not 1.3 * h < row[0].y - w.y < min(height, 6 * dx):
                continue
            t = (w.x - row[0].x) * (len(row) - 1) / (row[-1].x - row[0].x)
            k = round(t)
            if 0 <= k < len(row) and abs(w.x - row[k].x) < 0.24 * dx:
                levels[k].append(w)
            elif "%" in w.text and 0 <= int(t) < len(intervals) and abs(t - int(t) - 0.5) < 0.2:
                intervals[int(t)].append(w)
        # Leave a scale-retry cue for repeated, aligned numeric labels whose
        # ambiguity or missing members prevent an explicit series reading.
        seen = [group[0] for group in levels if len(group) == 1]
        if (
            len(seen) >= max(2, ceil(0.60 * len(row)))
            and max(w.y for w in seen) - min(w.y for w in seen) >= 2 * h
        ):
            candidates.append(
                dict(
                    kind="incomplete_plot", **_record(row + seen), tick_word_ids=[w.id for w in row]
                )
            )
        if any(len(group) != 1 for group in levels):
            continue
        labels = [group[0] for group in levels]
        if (
            len({"%" in w.text for w in labels}) > 1
            or max(w.y for w in labels) - min(w.y for w in labels) < 2 * h
        ):
            continue
        fit = _fit([(w.y, float(w.value)) for w in labels])
        if not fit:
            continue
        marks = []
        points, spans, members = [], [], []
        for i, (tick, label) in enumerate(zip(row, labels, strict=True)):
            point = dict(
                x=tick.text,
                y=label.text,
                value=label.value,
                tick_word_id=tick.id,
                label_word_id=label.id,
                label_box=list(label.box),
            )
            if image is not None:
                pos = _mark(image, image.width / width, image.height / height, tick, label)
                if pos is not None:
                    marks.append((pos, float(label.value)))
                    point["mark_y"] = pos
            points.append(point)
            members.extend([tick, label])
            if i < len(intervals) and len(intervals[i]) == 1:
                w = intervals[i][0]
                spans.append(
                    dict(start=tick.text, end=row[i + 1].text, text=w.text, word_ids=[w.id])
                )
                members.append(w)
        yield (
            members,
            dict(
                kind="printed_series",
                box=_box(members),
                points=points,
                intervals=spans,
                printed_label_fit=fit,
                mark_fit=_fit(marks) if len(marks) >= 3 else None,
            ),
        )


def _edge(w, edge):
    return w.x if edge == "center" else w.box[2 if edge == "right" else 0]


def _anchors(body, h):
    """Select a stable alignment by distinct row support, then residual."""
    best = None
    for edge in ("right", "center", "left"):
        samples = sorted(
            (_edge(w, edge), i) for i, row in enumerate(body) for w in row if w.value is not None
        )
        groups = []
        for x, i in samples:
            if not groups or x - groups[-1][0][0] > 1.1 * h:
                groups.append([])
            groups[-1].append((x, i))
        anchors, score, err = [], 0, 0
        for group in groups:
            n = len({i for x, i in group})
            if n < max(2, ceil(0.45 * len(body))) or n != len(group):
                continue
            x = median(x for x, i in group)
            anchors.append(x)
            score += n
            err += sum(abs(j - x) for j, i in group)
        if best is None or (score, -err) > best[0]:
            best = (score, -err), anchors, edge
    return best[1:]


def _headers(above, body, centers, pitch, step, h, lines):
    paths, headers, members = [[] for _ in centers], [], []
    top = median(w.y for w in body[0])
    for row in reversed(above):
        if top - median(w.y for w in row) > 2.35 * pitch:
            break
        groups = _runs(row, 1.45 * h)
        if any(_box(g)[2] - _box(g)[0] > 1.7 * step for g in groups):
            break
        for g in reversed(groups):
            x0, _, x1, _ = _box(g)
            center = (x0 + x1) / 2
            if center < centers[0] - 0.58 * step:
                if x0 > _box(body[0])[0] - step / 2:
                    members.extend(g)
                    headers.insert(0, dict(**_record(g), role="stub", columns=[]))
                continue
            if center > centers[-1] + 0.5 * step:
                continue
            start = min(range(len(centers)), key=lambda i: abs(centers[i] - center))
            cols = [start]
            # Visible separators at the header's own height establish arbitrary
            # spans, including parent groups wider than two child columns.
            y = median(w.y for w in g)
            rules = [
                (a + c) / 2
                for a, b, c, d in lines
                if abs(a - c) < 0.25 * h and min(b, d) < y < max(b, d)
            ]
            left = max((x for x in rules if x < center), default=None)
            right = min((x for x in rules if x > center), default=None)
            covered = []
            if left is not None and right is not None:
                covered = [k for k, x in enumerate(centers) if left < x < right]
            if covered and (len(covered) == 1 or all(paths[k] for k in covered)):
                cols = covered
            elif abs(centers[start] - center) > 0.28 * step:
                lo = start if center > centers[start] else start - 1
                if (
                    0 <= lo < len(centers) - 1
                    and paths[lo]
                    and paths[lo + 1]
                    and abs((centers[lo] + centers[lo + 1]) / 2 - center) <= 0.19 * step
                ):
                    cols = [lo, lo + 1]
            rec = _record(g)
            headers.insert(0, dict(**rec, role="column", columns=cols))
            for c in cols:
                paths[c].insert(0, rec["text"])
            members.extend(g)
    return paths, headers, members


def _tables(rows, lines, h):
    candidates = []
    counts = [sum(w.value is not None for w in row) for row in rows]
    for i, row in enumerate(rows):
        # Keep one sparse row between two denser rows in the same body.
        interior = i > 0 and i + 1 < len(rows) and counts[i - 1] >= 2 and counts[i + 1] >= 2
        if counts[i] < 2 and not (counts[i] == 1 and interior):
            continue
        if not candidates or i != candidates[-1][-1] + 1 or row[0].y - rows[i - 1][0].y > 5 * h:
            candidates.append([])
        candidates[-1].append(i)
    for indices in candidates:
        if len(indices) < 3:
            continue
        body = [rows[i] for i in indices]
        anchors, align = _anchors(body, h)
        if len(anchors) < 2:
            continue
        # A row of centered numeric headings can precede right-aligned
        # amounts. Require a systematic displacement from the body anchors.
        if len(body) > 3:
            heading = [w for w in body[0] if w.value is not None]
            if len(heading) == len(anchors):
                offsets = [_edge(w, align) - x for w, x in zip(heading, anchors, strict=True)]
                if abs(median(offsets)) > 1.3 * h and max(offsets) - min(offsets) < h:
                    body, indices = body[1:], indices[1:]
                    anchors, align = _anchors(body, h)
                    if len(anchors) < 2:
                        continue
        step = median(b - a for a, b in pairwise(anchors))
        if step < 2 * h:
            continue
        top, bottom = body[0][0].y, body[-1][0].y
        pitch = (bottom - top) / (len(body) - 1)
        rules = sorted(
            (a + c) / 2
            for a, b, c, d in lines
            if abs(a - c) < h * 0.25
            and min(b, d) <= top + h
            and max(b, d) >= bottom - h
            and abs(b - d) > h
        )
        centers = []
        for x in anchors:
            left = max((v for v in rules if v < x), default=None)
            right = min((v for v in rules if v > x), default=None)
            if left is not None and right is not None and 0.5 * step < right - left < 1.8 * step:
                centers.append((left + right) / 2)
            else:
                # With no rules, allow a modest inner cell margin.
                centers.append(
                    x + {"left": 1, "center": 0, "right": -1}[align] * (0.5 * step - 0.7 * h)
                )
        if any(b - a < h for a, b in pairwise(centers)):
            continue
        paths, headers, members = _headers(rows[: indices[0]], body, centers, pitch, step, h, lines)
        records = []
        for row in body:
            parts, label = [[] for _ in centers], []
            for w in row:
                loc = _edge(w, align)
                k = min(range(len(anchors)), key=lambda j: abs(anchors[j] - loc))
                if w.value is not None and abs(anchors[k] - loc) < 1.2 * h:
                    parts[k].append(w)
                elif w.x < centers[0] - 0.48 * step:
                    label.append(w)
                else:
                    parts[min(range(len(centers)), key=lambda j: abs(centers[j] - w.x))].append(w)
            cells = []
            for path, ws in zip(paths, parts, strict=True):
                rec = _record(ws)
                cells.append(dict(**rec, path=path, value=_amount(rec["text"])))
            records.append(
                dict(
                    label=_record(label)["text"], label_word_ids=[w.id for w in label], cells=cells
                )
            )
            members.extend(row)
        valid = [sum(c["value"] is not None for c in r["cells"]) for r in records]
        if min(valid) < 1 or sum(n >= 2 for n in valid) < 2:
            continue
        yield (
            members,
            dict(
                box=_box(members),
                alignment=align,
                column_centers=centers,
                headers=headers,
                column_paths=paths,
                rows=records,
            ),
        )


def _suspicions(rows, h):
    """Aligned numeric slots and nearby sequence gaps are review evidence only."""
    slots = []
    for i, row in enumerate(rows):
        if len(row) < 2:
            continue
        w = row[-1]
        if not re.fullmatch(r"[0-9lIoOSB]{1,8}", w.text) or not any(c.isdigit() for c in w.text):
            continue
        if w.box[0] - row[-2].box[2] < h and not row[-2].text.endswith(".."):
            continue
        slots.append((i, w))
    for j, (i, w) in enumerate(slots):
        if w.text.isdigit():
            continue
        peers = [
            v
            for k, v in slots[max(0, j - 6) : j + 7]
            if abs(i - k) <= 6 and abs(v.box[2] - w.box[2]) < 1.2 * h and v.text.isdigit()
        ]
        if len(peers) >= 3:
            yield dict(kind="numeric_slot", **_record([w]), peer_word_ids=[v.id for v in peers])
    for row in rows:
        for a, b in pairwise(row):
            if a.box == b.box and a.text == b.text:
                yield dict(kind="coincident_text", **_record([a, b]))


def _cut(blocks, axis, minimum):
    """Find the widest projection gap. Break ties towards a balanced split."""
    seq = sorted(blocks, key=lambda b: b["box"][axis])
    edge = seq[0]["box"][axis + 2]
    best = None
    for i in range(1, len(seq)):
        b = seq[i]["box"]
        gap = b[axis] - edge
        if gap >= minimum:
            candidate = gap, min(i, len(seq) - i), i
            if not best or candidate > best:
                best = candidate
        edge = max(edge, b[axis + 2])
    return (seq[: best[2]], seq[best[2] :]) if best else None


def _reading_order(blocks, h):
    pending = [blocks]
    while pending:
        region = pending.pop()
        if not region:
            continue
        if len(region) == 1:
            yield region[0]
            continue
        split = _cut(region, 0, 2 * h)
        if not split:
            split = _cut(region, 1, 0.25 * h)
        if split:
            pending.extend(reversed(split))
        else:
            yield from sorted(region, key=lambda b: (b["box"][1], b["box"][0]))


def _paragraphs(blocks, h):
    output = []
    for block in blocks:
        if output and output[-1]["role"] == block["role"] == "text":
            prev = output[-1]
            a, b = prev["box"], block["box"]
            if (
                abs(a[0] - b[0]) <= h
                and -0.15 * h <= b[1] - a[3] <= 0.85 * h
                and a[2] - a[0] >= 10 * h
                and not re.match(r"^(?:[•*]|\d+[.)])\s", block["text"])
            ):
                prev["box"] = [min(a[0], b[0]), a[1], max(a[2], b[2]), b[3]]
                prev["word_ids"].extend(block["word_ids"])
                prev["text"] += "\n" + block["text"]
                continue
        output.append(block)
    return output


def analyze(words, width, height, lines, image=None):
    """Analyze one page. Pass only visible words, strokes and final composited pixels.

    Boxes use top-left page coordinates. Returned IDs always refer to input words.
    Cells preserve printed values and signed decimal strings in displayed units.
    An empty cell means no word was assigned. It makes no claim of a verified blank.
    """
    if not (width > 0 and height > 0 and isfinite(width) and isfinite(height)):
        raise ValueError("expected positive finite page dimensions")
    ws = [_Word(w["id"], w["text"], tuple(w["box"])) for w in words]
    if len({w.id for w in ws}) != len(ws):
        raise ValueError("duplicate word id")
    h = median([w.h for w in ws if w.h > 1e-6] or [1])
    lines = (
        [line for line in lines if len(line) == 4 and all(isfinite(x) for x in line)]
        if lines is not None
        else []
    )
    rows = _by_y(ws)
    blocks, tables, charts, claimed = [], [], [], set()

    def claim(role, members, detail, objects):
        if any(w.id in claimed for w in members):
            return
        ordered = _by_y(members)
        rec = _record([w for row in ordered for w in row])
        rec["text"] = "\n".join(_record(row)["text"] for row in ordered)
        rec[role + "_index"] = len(objects)
        blocks.append(dict(role=role, **rec))
        objects.append(detail)
        claimed.update(rec["word_ids"])

    for members, chart in _bars(rows, lines, h):
        chart["scale_note"] = _scale_note(rows, chart["box"], h)
        claim("chart", members, chart, charts)
    candidates = []
    for members, chart in _charts(rows, width, height, image, claimed, candidates):
        chart["scale_note"] = _scale_note(rows, chart["box"], h)
        claim("chart", members, chart, charts)
    remaining = _by_y([w for w in ws if w.id not in claimed]) if claimed else rows
    for members, table in _tables(remaining, lines, h):
        claim("table", members, table, tables)

    free = _by_y([w for w in ws if w.id not in claimed]) if tables else remaining
    anomalies = list(_suspicions(free, h))
    anomalies.extend(c for c in candidates if claimed.isdisjoint(c["word_ids"]))
    for row in free:
        # Preserve a single line for an index entry with a distant numeric
        # locator. A text-column gutter still splits ordinary prose.
        groups = _runs(row, 2.25 * h)
        if (
            len(groups) == 2
            and len(groups[-1]) == 1
            and re.fullmatch(r"[0-9lIoOSB]{1,8}", groups[-1][0].text)
            and any(ch.isdigit() for ch in groups[-1][0].text)
        ):
            groups = [row]
        for group in groups:
            rec = _record(group)
            ratio = median(w.h for w in group) / h
            if ratio >= 1.32 and sum(c.isalpha() for c in rec["text"]) >= 2 and len(group) <= 20:
                blocks.append(dict(role="heading", level=1 if ratio >= 1.8 else 2, **rec))
            else:
                blocks.append(dict(role="text", **rec))
    blocks = _paragraphs(_reading_order(blocks, h), h)
    anomalies.extend(_section_gaps(blocks))
    anomalies.extend(_check_cells(tables, image, width, height))
    owned = [ident for block in blocks for ident in block["word_ids"]]
    if len(owned) != len(ws) or set(owned) != {w.id for w in ws}:
        raise RuntimeError("word ownership invariant failed")
    return dict(
        blocks=blocks,
        tables=tables,
        charts=charts,
        anomalies=anomalies,
        diagnostics=dict(
            input_words=len(ws),
            assigned_words=len(owned),
            row_bands=len(rows),
            median_word_height=h,
        ),
    )


def _check_cells(tables, image, width, height):
    """Find unassigned ink in the interior of nominally empty table cells."""
    if image is None:
        return
    import numpy as np

    sx, sy = image.width / width, image.height / height
    for ti, table in enumerate(tables):
        centers = table["column_centers"]
        for ri, row in enumerate(table["rows"]):
            filled = [cell["box"] for cell in row["cells"] if cell["box"]]
            y0 = median(b[1] for b in filled)
            y1 = median(b[3] for b in filled)
            for i, cell in enumerate(row["cells"]):
                if cell["word_ids"]:
                    continue
                left = centers[i - 1] if i else 2 * centers[0] - centers[1]
                right = centers[i + 1] if i + 1 < len(centers) else 2 * centers[-1] - centers[-2]
                x0 = max(0, centers[i] - 0.4 * (centers[i] - left))
                x1 = min(width, centers[i] + 0.4 * (right - centers[i]))
                crop = (
                    round(sx * x0),
                    max(0, round(sy * y0)),
                    round(sx * x1),
                    min(image.height, round(sy * y1)),
                )
                if crop[2] - crop[0] < 6 or crop[3] - crop[1] < 4:
                    continue
                patch = image.crop(crop).convert("L")
                patch.thumbnail((128, 48))
                gray = np.asarray(patch, dtype=np.float32)
                ink = abs(gray - np.median(gray)) > 55
                if (
                    0.025 < float(ink.mean()) < 0.52
                    and float(ink.any(axis=1).mean()) > 0.45
                    and float(ink.any(axis=0).mean()) > 0.12
                ):
                    yield dict(
                        kind="unassigned_cell_ink",
                        box=[x0, y0, x1, y1],
                        table_index=ti,
                        row=ri,
                        column=i,
                        word_ids=[],
                        ink_fraction=float(ink.mean()),
                    )


def _section_gaps(blocks):
    # Require three observed siblings. A gap prompts review, never insertion.
    groups = {}
    for b in blocks:
        if b["role"] != "heading":
            continue
        match = re.match(r"^(\d{1,3}(?:\.\d{1,3})*)[.)]?\s+\D", b["text"])
        if match:
            *parent, seq = map(int, match[1].split("."))
            groups.setdefault((b["level"], tuple(parent)), []).append((seq, b))
    for seq in groups.values():
        if len(seq) < 3 or not all(i[0] < j[0] for i, j in pairwise(seq)):
            continue
        for (a, left), (b, right) in pairwise(seq):
            if b > a + 1:
                yield dict(
                    kind="section_gap",
                    box=right["box"],
                    word_ids=right["word_ids"],
                    preceding_word_ids=left["word_ids"],
                    previous=a,
                    current=b,
                )


def _pipe_row(items):
    return (
        "| "
        + " | ".join(s.replace("\\", "\\\\").replace("|", "\\|").replace("\n", " ") for s in items)
        + " |"
    )


def render_markdown(result):
    """Render reviewable page text. Preserve printed numbers, blanks and header paths."""
    out = []
    for block in result["blocks"]:
        role = block["role"]
        if role == "table":
            table = result["tables"][block["table_index"]]
            stub = " ".join(h["text"] for h in table["headers"] if h["role"] == "stub")
            headings = [stub] + [" / ".join(path) for path in table["column_paths"]]
            grid = [_pipe_row(headings), _pipe_row(["---"] * len(headings))]
            for row in table["rows"]:
                grid.append(_pipe_row([row["label"]] + [c["text"] for c in row["cells"]]))
            out.append("\n".join(grid))
        elif role == "chart":
            chart = result["charts"][block["chart_index"]]
            if chart.get("kind") == "outlined_bars":
                # Unprinted estimates are retained in JSON as intervals.
                out.append(block["text"])
                continue
            changes = {s["start"]: s["text"] for s in chart["intervals"]}
            grid = []
            for point in chart["points"]:
                grid.append(f"{point['x']}  {point['y']}")
                if point["x"] in changes:
                    grid.append(changes[point["x"]])
            out.append("  \n".join(grid))
        elif role == "heading":
            out.append("#" * block["level"] + " " + block["text"])
        else:
            out.append(block["text"])
    return "\n\n".join(out)


def _axis_intervals(ticks, tops, drift, stroke):
    """Conservative value bounds for a linear vertical axis.

    Every pair of labels constrains the positive slope magnitude. Intersect all
    such ranges, then intersect all implied value bounds at each observed top.
    This assumes tick centers within drift and bar edges within stroke.
    """
    samples = [(w.y, float(w.value)) for w in ticks]
    low, high = 0, float("inf")
    for i, (y, v) in enumerate(samples):
        for yn, vn in samples[i + 1 :]:
            distance = yn - y
            if distance <= 2 * drift or v <= vn:
                return None
            low = max(low, (v - vn) / (distance + 2 * drift))
            high = min(high, (v - vn) / (distance - 2 * drift))
    if not (0 < low <= high < float("inf")):
        return None
    bounds = []
    for y in tops:
        lo = max(min(v + m * (t - y - drift - stroke) for m in (low, high)) for t, v in samples)
        hi = min(max(v + m * (t - y + drift + stroke) for m in (low, high)) for t, v in samples)
        if not (isfinite(lo) and isfinite(hi) and lo <= hi):
            return None
        bounds.append([lo, hi])
    return bounds


def _bars(rows, lines, h):
    """Locate separated, outlined bars sharing one visible horizontal baseline."""
    if not lines:
        return
    tol = 0.15 * h
    # Index the tops of vertical edges so each horizontal stroke can query
    # its two endpoints without scanning all other strokes.
    edges, caps = {}, []
    for a, b, c, d in lines:
        if abs(a - c) <= tol and abs(d - b) >= h:
            x, y, end = (a + c) / 2, min(b, d), max(b, d)
            edges.setdefault((round(x / tol), round(y / tol)), []).append((x, y, end))
        elif abs(b - d) <= tol and abs(c - a) >= h:
            caps.append((min(a, c), max(a, c), (b + d) / 2))

    def side(x, y):
        ends = []
        for i in (-1, 0, 1):
            for j in (-1, 0, 1):
                for a, b, end in edges.get((round(x / tol) + i, round(y / tol) + j), ()):
                    if abs(x - a) <= tol and abs(y - b) <= tol:
                        ends.append(end)
        if ends and max(ends) - min(ends) <= tol:
            return median(ends)
        return None

    rectangles = []
    for x0, x1, top in caps:
        left, right = side(x0, top), side(x1, top)
        if left is not None and right is not None and abs(left - right) <= tol:
            rectangles.append((x0, x1, top, (left + right) / 2))
    series = []
    for rect in sorted(rectangles, key=lambda r: r[3]):
        if not series or rect[3] - series[-1][0][3] > tol:
            series.append([])
        series[-1].append(rect)
    for bars in series:
        if len(bars) < 3:
            continue
        bars.sort()
        if any(a[1] + 0.3 * h > b[0] for a, b in pairwise(bars)):
            continue
        start, end = bars[0][0], bars[-1][1]
        base = median(r[3] for r in bars)
        if not any(
            x0 < start + tol and x1 > end - tol and abs(y - base) <= tol for x0, x1, y in caps
        ):
            continue
        # Link the unique nearby zero tick, then collect its right-aligned axis.
        words = [w for row in rows for w in row]
        zeros = [
            w
            for w in words
            if w.value is not None
            and float(w.value) == 0
            and start - 8 * h < w.box[2] < start
            and abs(w.y - base) <= 0.45 * h
        ]
        if len(zeros) != 1:
            continue
        zero = zeros[0]
        top = min(r[2] for r in bars)
        ticks = sorted(
            [
                w
                for w in words
                if w.value is not None
                and abs(w.box[2] - zero.box[2]) < 0.55 * h
                and top - (base - top) < w.y <= zero.y
            ],
            key=lambda w: w.y,
        )
        if not (3 <= len(ticks) <= 32 and ticks[0].y <= top + tol):
            continue
        if len({"%" in w.text for w in ticks}) != 1:
            continue
        fit = _fit([(w.y, float(w.value)) for w in ticks])
        bounds = _axis_intervals(ticks, [r[2] for r in bars], 0.35 * h, tol)
        if fit is None or bounds is None:
            continue
        keys, points = [], []
        for (x0, x1, y0, y1), interval in zip(bars, bounds, strict=True):
            labels = [w for w in words if base + 0.2 * h < w.y < base + 3 * h and x0 < w.x < x1]
            if len(labels) != 1:
                break
            w = labels[0]
            keys.append(w)
            points.append(
                dict(
                    x=w.text,
                    tick_word_id=w.id,
                    y=None,
                    value=None,
                    value_interval=interval,
                    bar_box=[x0, y0, x1, y1],
                )
            )
        if len(points) == len(bars):
            members = ticks + keys
            yield (
                members,
                dict(
                    kind="outlined_bars",
                    box=_box(members),
                    points=points,
                    intervals=[],
                    axis_ticks=[_record([w]) for w in ticks],
                    axis_fit=fit,
                    tick_tolerance=0.35 * h,
                    stroke_tolerance=tol,
                ),
            )
