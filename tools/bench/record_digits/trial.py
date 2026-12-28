"""Matched Type 1 statement pages. Generate in a fresh directory outside the repo.

python trial.py ROOT
librarian parse ROOT/pdfs -o ROOT/out --create-output --plain --words --furniture
python trial.py ROOT --layouts ROOT/out
"""

import argparse
import json
from collections import Counter, defaultdict
from hashlib import sha256
from itertools import pairwise
from pathlib import Path

from blake3 import blake3

LOCK = "5fdf4f34671445bcece3b4c3abfb1a498b84bb9a73317357380cf8e609386800"
DIGITS = "zero one two three four five six seven eight nine".split()
FACES = [
    ("Helvetica", list(range(48, 58))),
    ("Times-Roman", [48, 163, 161, 167, 166, 165, 168, 164, 162, 57]),
    ("Courier", [48, 52, 56, 51, 50, 55, 53, 49, 54, 57]),
]
VARIANTS = {
    "coherent": "0123456789",
    "swap": "0723456189",
    "cycle": "3456789012",
    "partial_coherent": "0123456789",
    "partial_swap": "0723456189",
}
HEAD = ["Account", "Opening", "Change", "Closing"]
LABELS = ["Payroll", "Freight", "Supplies", "Rent", "Travel", "Insurance", "Repairs", "Utilities"]
X = [32, 171, 309, 447, 585]
Y = [40 + 26 * i for i in range(len(LABELS) + 2)]


def rows(index):
    yield HEAD
    for i, label in enumerate(LABELS):
        opening = 112087 + ((i * 389417 + index * 936719) % 3817295)
        delta = 356 + ((i * 7643 + index * 839) % 50001)
        sign = i % 3
        if sign:
            delta *= -1
        change = f"{delta / 100:,.2f}" if sign != 2 else f"({-delta / 100:,.2f})"
        yield [label, f"{opening / 100:,.2f}", change, f"{(opening + delta) / 100:,.2f}"]


def stream(body):
    return f"<< /Length {len(body)} >>\nstream\n{body}\nendstream"


def make_pdf(grid, face, codes, variant):
    # Standard WinAnsi digits supply an independent visual reference for every variant.
    encoding = "/WinAnsiEncoding"
    translation = {}
    extras = []
    if variant:
        translation = {48 + i: c for i, c in enumerate(codes)}
        active = range(1, 9) if variant.startswith("partial") else range(10)
        names = " ".join(f"{codes[i]} /{DIGITS[i]}" for i in active)
        encoding = f"<< /BaseEncoding /WinAnsiEncoding /Differences [{names}] >> /ToUnicode 7 0 R"
        mapping = {c: ord(VARIANTS[variant][i]) for i, c in enumerate(codes)}
        mapping.update({ord(c): ord(c) for c in "(),.-"})
        pairs = "\n".join(f"<{k:02X}> <{v:04X}>" for k, v in sorted(mapping.items()))
        extras.append(
            stream(f"""/CIDInit /ProcSet findresource begin
12 dict begin begincmap
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def
/CMapName /Amounts def /CMapType 2 def
1 begincodespacerange <00> <FF> endcodespacerange
{len(mapping)} beginbfchar
{pairs}
endbfchar
endcmap CMapName currentdict /CMap defineresource pop end end""")
        )
    ops = ["0.6 w"]
    ops += [f"{x} {320 - Y[0]} m {x} {320 - Y[-1]} l S" for x in X]
    ops += [f"{X[0]} {320 - y} m {X[-1]} {320 - y} l S" for y in Y]
    for r, row in enumerate(grid):
        for j, text in enumerate(row):
            amount = r > 0 and j > 0
            data = text.translate(translation) if amount else text
            literal = data.encode("latin1").hex()
            font = "A" if amount else "L"
            ops.append(f"BT /{font} 12 Tf {X[j] + 12} {320 - Y[r] - 17} Td <{literal}> Tj ET")
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 620 320] /Contents 4 0 R "
        "/Resources << /Font << /L 5 0 R /A 6 0 R >> >> >>",
        stream("\n".join(ops)),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        f"<< /Type /Font /Subtype /Type1 /BaseFont /{face} /Encoding {encoding} >>",
        *extras,
    ]
    pdf = "%PDF-1.4\n"
    offsets = ["0000000000 65535 f \n"]
    for i, obj in enumerate(objects, 1):
        offsets.append(f"{len(pdf):010} 00000 n \n")
        pdf += f"{i} 0 obj\n{obj}\nendobj\n"
    start = len(pdf)
    pdf += f"xref\n0 {len(offsets)}\n" + "".join(offsets)
    pdf += f"trailer\n<< /Root 1 0 R /Size {len(offsets)} >>\nstartxref\n{start}\n%%EOF\n"
    return pdf.encode("ascii")


def raster(pdf):
    import pymupdf

    with pymupdf.open(stream=pdf, filetype="pdf") as doc:
        if doc.is_repaired or len(doc) != 1:
            raise ValueError("Invalid PDF")
        return doc[0].get_pixmap(dpi=144, colorspace=pymupdf.csGRAY).samples


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i, (face, codes) in enumerate(FACES):
        grid = list(rows(i))
        reference = raster(make_pdf(grid, face, None, None))
        for variant, digits in VARIANTS.items():
            name = f"statement-{i}-{variant}"
            pdf = make_pdf(grid, face, codes, variant)
            if raster(pdf) != reference:
                raise ValueError(f"Glyphs changed in {name}")
            (folder / f"{name}.pdf").write_bytes(pdf)
            key[name] = dict(
                variant=variant,
                digits=digits,
                grid=grid,
                x=X,
                y=Y,
                source=blake3(pdf).hexdigest(),
                raster=sha256(reference).hexdigest(),
            )
    (root / "key.json").write_text(json.dumps(key, sort_keys=True, indent=2) + "\n")


def measure(layout, key):
    (page,) = layout["pages"]
    words = page["words"]
    slots = defaultdict(list)
    for i, word in enumerate(words):
        b = word["bbox"]
        x, y = b["x"] + b["w"] / 2, b["y"] + b["h"] / 2
        for r, (t, bottom) in enumerate(pairwise(key["y"])):
            if t <= y < bottom:
                for j, (lft, right) in enumerate(pairwise(key["x"])):
                    if lft <= x < right:
                        slots[r, j].append(i)
    tables = [e for e in layout["document"]["elements"] if e.get("cells")]
    cells = tables[0]["cells"] if len(tables) == 1 else []
    addr = {(c["row"], c["col"]): c for c in cells}
    if len(addr) != len(cells):
        raise ValueError("Duplicate anchor")
    grid = key["grid"]
    out = Counter(pages=1, one_table=int(len(tables) == 1))

    def proven(a):
        c = addr.get(a, {})
        ids = slots[a]
        return (
            bool(ids)
            and c.get("rowspan", 1) == c.get("colspan", 1) == 1
            and sorted(c.get("words", [])) == ids
            and c["text"] == grid[a[0]][a[1]]
        )

    trans = str.maketrans("0123456789", key["digits"])
    for r, row in enumerate(grid[1:], 1):
        for j, amount in enumerate(row[1:], 1):
            ids = sorted(slots[r, j], key=lambda k: words[k]["bbox"]["x"])
            raw = "".join(words[k]["text"] for k in ids)
            flagged = any(words[k].get("reread") is True for k in ids)
            conflict = amount != amount.translate(trans)
            exact = raw == amount and proven((r, 0)) and proven((0, j)) and proven((r, j))
            out["amounts"] += 1
            out["word_exact"] += int(raw == amount)
            out["row_column_exact"] += int(exact)
            out["conflicts"] += int(conflict)
            out["conflicts_exact"] += int(conflict and exact)
            out["conflicts_exact_reread"] += int(conflict and exact and flagged)
            out["unaffected_reread"] += int(not conflict and flagged)
            out["wrong_reread"] += int(raw != amount and flagged)
    out["perfect_pages"] += int(out["amounts"] == out["row_column_exact"])
    return out


def run(root, layouts):
    if not layouts:
        generate(root)
    raw = (root / "key.json").read_bytes()
    digest = sha256(raw).hexdigest()
    if digest != LOCK:
        raise ValueError(f"Unexpected input key {digest}")
    keys = json.loads(raw)
    for name, item in keys.items():
        if blake3((root / "pdfs" / f"{name}.pdf").read_bytes()).hexdigest() != item["source"]:
            raise ValueError("Source changed")
    if not layouts:
        print(digest)
        return
    events = [json.loads(s) for s in (layouts / "librarian-parse.jsonl").read_text().splitlines()]
    if len(events) != len(keys) or {e["name"] for e in events} != set(keys):
        raise ValueError("Incomplete parse")
    totals = defaultdict(Counter)
    for event in events:
        name = event["name"]
        key = keys[name]
        status = event["result"]
        if event["status"] != "parsed" or status.get("note") or status.get("kept") or status["attempts"] != 1:
            raise ValueError("Failed, degraded, reused or retried parse")
        payload = (layouts / f"{name}.layout.json").read_bytes()
        layout = json.loads(payload)
        if layout["source_blake3"] != key["source"] or blake3(payload).hexdigest() != status["layout_blake3"]:
            raise ValueError("Layout mismatch")
        totals[key["variant"]].update(measure(layout, key))
    print(json.dumps(dict(lock=LOCK, results=totals), indent=2, sort_keys=True))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--layouts", type=Path)
    args = parser.parse_args()
    run(args.root, args.layouts)
