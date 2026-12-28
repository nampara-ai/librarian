"""Create and score paired, synthetic, single-table financial PDFs."""

import argparse
import hashlib
import json
import random
import re
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

SEED = 71247061
MANIFEST = "8578c6a3a57bcf3bbc9d2c3b7a899d707adcaa74352cb0673c50e1444429aab0"
LABELS = [
    "Network supplies",
    "Vendor credits",
    "Accrued payroll",
    "Facility costs",
    "Contracted services",
    "Travel expenses",
    "Consulting fees",
    "Reserve transfer",
    "Metered utilities",
    "Lease renewals",
]
VARIANTS = ("original", "new_values", "period_swap", "unit_switch")
# Printed representation, style of ruling, font, line pitch, wrapped labels.
LAYOUTS = {
    "office": ("flat", "grid", "Helvetica", 20, False),
    "broadsheet": ("flat", "plain", "Times-Roman", 22, False),
    "terminal": ("flat", "rows", "Courier", 19, False),
    "banded": ("flat", "bands", "Helvetica", 23, False),
    "book": ("groups", "grid", "Helvetica", 21, False),
    "abstract": ("groups", "plain", "Times-Roman", 23, False),
    "lined": ("groups", "rows", "Times-Roman", 19, False),
    "shade": ("groups", "bands", "Helvetica", 21, False),
    "panels": ("groups", "sections", "Helvetica", 22, False),
    "inset": ("groups", "inset", "Helvetica", 22, False),
    "wrapped": ("groups", "grid", "Times-Roman", 34, True),
    "columnar": ("groups", "cols", "Courier", 21, False),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def ledgers():
    rng = random.Random(SEED)  # noqa: S311 - deterministic test data
    labels = rng.sample(LABELS, len(LABELS))
    years = rng.sample(range(2015, 2027), 2)

    def make_values():
        values = []
        for i in range(len(labels)):
            row = []
            for j in range(4):
                v = rng.randrange(10123, 9765400)
                row.append(-v if (i + 2 * j) % 4 == 1 else v)
            values.append(row)
        # Equal amounts across periods, across sections and on distinct lines.
        values[0][1] = values[0][0]
        values[4][2] = values[4][0]
        values[8][3] = values[2][1]
        values[2][0], values[7][2], values[5][3] = None, None, None
        values[6][0] = 0
        return values

    original, alternate = make_values(), make_values()
    for variant in VARIANTS:
        unit = "EUR" if variant == "unit_switch" else "USD"
        cols = [(f"{sector} {unit}", str(y)) for sector in ("East", "West") for y in years]
        perm = (1, 0, 3, 2) if variant == "period_swap" else (0, 1, 2, 3)
        data = alternate if variant == "new_values" else original
        yield variant, labels, [cols[j] for j in perm], [[row[j] for j in perm] for row in data]


def render(path, family, labels, heads, data):
    from reportlab.pdfgen.canvas import Canvas

    style, rule, font, pitch, wrap = LAYOUTS[family]
    bold = {"Times-Roman": "Times-Bold", "Helvetica": "Helvetica-Bold", "Courier": "Courier-Bold"}[
        font
    ]
    rng = random.Random(f"{SEED}/{family}")  # noqa: S311 - deterministic test data
    width, height = 792, 612
    x0, y0 = rng.randint(40, 56), rng.randint(89, 110)
    stub = 112 if wrap else rng.randint(163, 194)
    xs = [x0, x0 + stub]
    for _ in range(4):
        xs.append(xs[-1] + rng.randint(108, 123))
    depth = 1 if style == "flat" else 2
    ys = [y0 + i * pitch for i in range(len(labels) + depth + 1)]
    c = Canvas(str(path), pagesize=(width, height), invariant=1, pageCompression=0)
    c.setFont(bold, 16)
    c.drawString(x0, height - 49, "Operating account summary")
    c.setFont(font, 10)
    c.drawString(x0, height - 68, "Movement by reporting period")
    c.setLineWidth(0.6)
    c.setStrokeGray(0.3)
    if rule == "bands":
        c.setFillGray(0.9)
        for r in range(depth, len(ys) - 1, 2):
            c.rect(x0, height - ys[r + 1], xs[-1] - x0, pitch, fill=1, stroke=0)
        c.setFillGray(0)
    for r, y in enumerate(ys):
        if rule in {"grid", "rows", "inset"} or (rule != "plain" and r in {0, depth, len(ys) - 1}):
            margin = 4 if rule == "inset" else 0
            start = xs[1] if depth == 2 and r == 1 else x0
            c.line(start + margin, height - y, xs[-1] - margin, height - y)
    for j, x in enumerate(xs):
        if rule in {"grid", "inset", "cols"} or (rule == "sections" and j in {0, 1, 3, 5}):
            start = ys[1] if depth == 2 and j in {2, 4} else y0
            c.line(x, height - start, x, height - ys[-1])

    def write(text, r, j, *, span=1, rows=1, align="center", size=10):
        lines = text.splitlines()
        face = bold if r < depth else font
        c.setFont(face, size)
        left, right = xs[j], xs[j + span]
        mid = (ys[r] + ys[r + rows]) / 2
        for i, line in enumerate(lines):
            w = c.stringWidth(line, face, size)
            if w > right - left - 9:
                raise ValueError(f"text overflow in {family}")
            x = {"center": (left + right - w) / 2, "left": left + 5, "right": right - w - 6}[align]
            c.drawString(x, height - mid - size * 0.31 - (i - (len(lines) - 1) / 2) * 12, line)

    write("Account", 0, 0, rows=depth, align="left")
    for j, (group, year) in enumerate(heads, 1):
        if depth == 1:
            write(f"{group} {year}", 0, j, size=9)
        else:
            if j % 2:
                write(group, 0, j, span=2)
            write(year, 1, j)
    boxes = []
    for i, (label, row) in enumerate(zip(labels, data, strict=True)):
        r = i + depth
        write(label.replace(" ", "\n") if wrap else label, r, 0, align="left")
        rects = []
        for j, v in enumerate(row, 1):
            rects.append([xs[j], ys[r], xs[j + 1], ys[r + 1]])
            if v is None:
                continue
            printed = f"{abs(v) // 100:,}.{abs(v) % 100:02d}"
            if v < 0:
                printed = f"({printed})" if font != "Courier" else f"-{printed}"
            write(printed, r, j, align="right")
        boxes.append(rects)
    c.showPage()
    c.save()
    return boxes


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True, exist_ok=False)
    inventory = {}
    for variant, labels, heads, data in ledgers():
        for family in LAYOUTS:
            token = digest(f"{SEED}/{variant}/{family}".encode())[:16]
            file = folder / (token + ".pdf")
            boxes = render(file, family, labels, heads, data)
            inventory[token] = dict(
                family=family,
                variant=variant,
                labels=labels,
                heads=heads,
                data=data,
                boxes=boxes,
                sha256=digest(file.read_bytes()),
            )
    (root / "truth.json").write_text(json.dumps(inventory, sort_keys=True) + "\n")


def normalized(text):
    return "".join(text.lower().split())


def cents(text):
    """Read a financial value. Spaces at punctuation are immaterial."""
    s = re.sub(r"\s*([,.])\s*", r"\1", text.strip().replace("−", "-"))
    if s.startswith("(") and s.endswith(")"):
        s = "-" + s[1:-1].strip()
    if not re.fullmatch(r"-?\s*(?:\d+|\d{1,3}(?:,\d{3})+)(?:\.\d{1,2})?", s):
        return None
    return int(Decimal("".join(s.split()).replace(",", "")) * 100)


def grounded(cell, rect, words):
    left, top, right, bottom = rect
    ids = cell.get("words", [])
    for idx in ids:
        b = words[idx]["bbox"]
        if not (left < b["x"] + b["w"] / 2 < right and top < b["y"] + b["h"] / 2 < bottom):
            return False
    return bool(ids)


def matrix(table):
    """Index printed cells by row and column. Spans cover every slot."""
    grid = defaultdict(list)
    for cell in table.get("cells", []):
        for row in range(cell["row"], cell["row"] + cell.get("rowspan", 1)):
            for col in range(cell["col"], cell["col"] + cell.get("colspan", 1)):
                grid[row, col].append(cell)
    return grid


def assess(doc, layout):
    labels = [normalized(s) for s in doc["labels"]]
    heads = [normalized("".join(p)) for p in doc["heads"]]
    want = sum(v is not None for row in doc["data"] for v in row)
    counts = Counter(files=1, targets=want, blanks=len(labels) * 4 - want)
    correct = set()
    resolved = 0
    if layout is None:
        counts.update(no_layout=1, misses=want)
        return counts, correct
    words = layout["pages"][0]["words"]
    tables = [t for t in layout["document"]["elements"] if t["role"] == "table"]
    counts["tables"] = len(tables)
    for i, row in enumerate(doc["data"]):
        for j, target in enumerate(row):
            if target is None:
                continue
            # Diagnostic independent of header recovery. Count each occupied
            # printed box only once, even when an export repeats its words.
            present = any(
                cents(cell["text"]) == target and grounded(cell, doc["boxes"][i][j], words)
                for t in tables
                for cell in t.get("cells", [])
            )
            counts["amount_at_source"] += int(present)
    if len(tables) != 1:
        counts.update(unresolved_table=1, misses=want)
        return counts, correct
    table = tables[0]
    grid = matrix(table)
    rows = defaultdict(list)
    for i in range(table["rows"]):
        if len(grid[i, 0]) == 1:
            label = normalized(grid[i, 0][0]["text"])
            if label in labels:
                rows[label].append(i)
    # The header is the complete nonempty prefix above the first matched
    # account. Each spanned cell contributes once per column it covers.
    first = min((i for matches in rows.values() for i in matches), default=0)
    columns = defaultdict(list)
    for col in range(1, table["cols"]):
        seen = set()
        path = ""
        for r in range(first):
            for cell in grid[r, col]:
                pos = cell["row"], cell["col"]
                if pos not in seen:
                    path += normalized(cell["text"])
                    seen.add(pos)
        columns[path].append(col)
    truth_rows = [rows[label] for label in labels]
    truth_cols = [columns[head] for head in heads]
    counts["row_matches"] = sum(len(x) == 1 for x in truth_rows)
    counts["path_matches"] = sum(len(x) == 1 for x in truth_cols)
    for i, row in enumerate(doc["data"]):
        for j, target in enumerate(row):
            if len(truth_rows[i]) != 1 or len(truth_cols[j]) != 1:
                continue
            cells = grid[truth_rows[i][0], truth_cols[j][0]]
            if len(cells) != 1:
                continue
            cell = cells[0]
            value = cents(cell["text"])
            if target is None:
                if value is not None:
                    counts["filled_blank"] += 1
                if not cell["text"].strip():
                    counts["blank_ok"] += 1
                continue
            if value is None:
                continue
            resolved += 1
            if value != target:
                counts["wrong_value"] += 1
            elif not grounded(cell, doc["boxes"][i][j], words):
                counts["unverified_position"] += 1
            else:
                counts["correct"] += 1
                correct.add((i, j))
    counts["misses"] = want - resolved
    ordered = truth_rows == [[first + i] for i in range(len(labels))]
    ordered &= truth_cols == [[j] for j in range(1, 5)]
    counts["exact_table"] = int(
        ordered
        and table["cols"] == 5
        and table["rows"] == first + len(labels)
        and counts["correct"] == want
        and counts["blank_ok"] == counts["blanks"]
    )
    return counts, correct


def get_layout(out, token):
    files = [
        p
        for p in out.rglob(token + "*.layout.json")
        if p.name in {token + ".layout.json", token + ".pdf.layout.json"}
    ]
    if len(files) > 1:
        raise ValueError("ambiguous layout")
    return json.loads(files[0].read_text()) if files else None


def score(root, out, before):
    raw = (root / "truth.json").read_bytes()
    if digest(raw) != MANIFEST:
        raise ValueError("trial manifest mismatch")
    truth = json.loads(raw)
    report = defaultdict(Counter)
    for token, doc in truth.items():
        if digest((root / "pdfs" / (token + ".pdf")).read_bytes()) != doc["sha256"]:
            raise ValueError("expected input changed")
        counts, correct = assess(doc, get_layout(out, token))
        if before is not None:
            base, earlier = assess(doc, get_layout(before, token))
            counts["before_correct"] = base["correct"]
            counts["before_wrong_value"] = base["wrong_value"]
            counts["before_layout_missing"] = base["no_layout"]
            counts["restored"] = len(correct - earlier)
            counts["lost"] = len(earlier - correct)
            counts["retained"] = len(earlier & correct)
            counts["improved"] = int(len(correct) > len(earlier))
            counts["declined"] = int(len(correct) < len(earlier))
            counts["tied"] = int(len(correct) == len(earlier))
        for key in ("all", doc["family"], doc["variant"]):
            report[key].update(counts)
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("generate", "score"))
    parser.add_argument("corpus", type=Path)
    parser.add_argument("out", nargs="?", type=Path)
    parser.add_argument("--versus", type=Path)
    args = parser.parse_args()
    if args.operation == "generate":
        generate(args.corpus)
    else:
        if args.out is None or not args.out.is_dir():
            parser.error("score needs an existing output directory")
        if args.versus is not None and not args.versus.is_dir():
            parser.error("--versus needs an existing output directory")
        score(args.corpus, args.out, args.versus)
