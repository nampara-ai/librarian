"""Generate unconfounded paired ledgers, including structurally ambiguous controls.
Requires Python 3.12, reportlab 4.4.10. Run in an empty scratch area.
Commands in an empty scratch directory, with B pointing to this file:
    python3 "$B" cases
    taskset -c 8 "$APP" --library "$LIB" parse cases/pdfs -o result --pdfium "$PDFIUM" \
        --create-output --words --furniture --link-labels --jobs 1 --json > status.jsonl
    python3 "$B" cases --score result [--before baseline_result]

The grid and band pair differ in horizontal ruling alone. The offset and orphan
controls move one numeric baseline or remove a row of values. Their source matrix
is kept before perturbation. These controls measure change from the prior parse
and carry no truth score. All cases share one synthetic generator.
"""
import argparse
import json
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path
from random import Random

from reportlab.pdfgen.canvas import Canvas


def generate(root):
    rng = Random(20781102)  # noqa: S311 - Reproducible benchmark sampling.
    pdfs = root / "pdfs"
    root.mkdir(parents=True, exist_ok=False)
    pdfs.mkdir()
    expected = {}
    names = ["Cedar Square", "East Annex", "Briar Court", "Oak Bay", "Fox Lane",
             "City Center", "Glen Falls", "South Block", "Rail Yard", "Basin"]
    fonts = ["Helvetica", "Times-Roman", "Courier"]
    for k in range(12):
        font = fonts[k % len(fonts)]
        ncols = 2 + k % 3
        nrows = 6 + (k * 3) % 5
        headings = ["Office", "Rental", "Tolls", "Freight", "Service"][:ncols + 1]
        records = []
        support = list(range(ncols)) * nrows
        support = support[:nrows]
        rng.shuffle(support)
        for i in range(nrows):
            row = [names[i]] + [""] * ncols
            for col in range(ncols):
                if col == support[i] or (k % 2 and i >= 2 and (i + col) % 3 == 0):
                    value = f"{rng.randrange(10, 9000):,}.{rng.randrange(100):02d}"
                    row[col + 1] = ("($" + value + ")") if i % 3 == 0 else ("$" + value)
            records.append(row)
        edges = [42] + [184 + (385 / ncols) * i for i in range(ncols + 1)]
        pitch = 19 + k % 5
        for option in ["band", "grid", "offset", "orphan"]:
            stem = f"case{k:02d}-{option}"
            canvas = Canvas(str(pdfs / f"{stem}.pdf"), pagesize=(612, 792), invariant=1)
            top = 690
            for x in edges:
                canvas.line(x, top, x, top - (nrows + 1) * pitch)
            for i in range(nrows + 2):
                if option == "grid" or i in [0, 1, nrows + 1]:
                    canvas.line(edges[0], top - i * pitch, edges[-1], top - i * pitch)
            canvas.setFont("Helvetica-Bold", 10)
            for x, text in zip(edges, headings, strict=False):
                canvas.drawString(x + 6, top - 13, text)
            canvas.setFont(font, 10)
            for r, row in enumerate(records):
                y = top - (r + 1) * pitch - 13
                canvas.drawString(edges[0] + 6, y, row[0])
                for c, text in enumerate(row[1:]):
                    if option == "orphan" and r == 3:
                        continue
                    if text:
                        delta = 7 if option == "offset" and r == 2 else 0
                        canvas.drawRightString(edges[c + 2] - 6, y + delta, text)
            canvas.save()
            expected[stem] = [headings] + records
    (root / "expected.json").write_text(json.dumps(expected, indent=2))


MATRIX_SHA = "f2a69a63bb839d8992077350793327f4aa6582da763ef7175e68d739bd72ae05"
INPUT_SHA = "8efa2288f9a322464eac5857a4265de1b51fcdff675f27ae5ca7a4b6ac8189b0"


def verify(root):
    digest = sha256()
    for file in sorted((root / "pdfs").glob("*.pdf")):
        digest.update(file.name.encode() + b"\0" + sha256(file.read_bytes()).digest())
    raw = (root / "expected.json").read_bytes()
    if digest.hexdigest() != INPUT_SHA or sha256(raw).hexdigest() != MATRIX_SHA:
        raise ValueError("Unexpected inputs. Use Python 3.12 with ReportLab 4.4.10 and zlib 1.4.")
    return json.loads(raw)


def read(folder, matrix):
    entries = [json.loads(row) for row in (folder / "librarian-parse.jsonl").read_text().splitlines()]
    if len(entries) != len(matrix) or {r["name"] for r in entries} != set(matrix):
        raise ValueError("Missing or repeated cases")
    if any(r["status"] != "parsed" or r["result"].get("note") or r["result"]["attempts"] != 1
           or r["result"].get("already_parsed") for r in entries):
        raise ValueError("Unclean run")
    outputs = {}
    for key in matrix:
        data = json.loads((folder / (key + ".layout.json")).read_bytes())
        tables = [e for e in data["document"]["elements"] if e.get("cells")]
        actual = {}
        if len(tables) == 1:
            table = tables[0]
            for c in table["cells"]:
                pos = c["row"], c["col"]
                if pos in actual:
                    raise ValueError("Duplicate cell anchor")
                actual[pos] = (c["text"], c.get("rowspan", 1), c.get("colspan", 1))
        outputs[key] = (data["source_blake3"], actual,
                        sha256((folder / (key + ".md")).read_bytes()).hexdigest())
    return outputs


def report(folder, before, matrix):
    result = defaultdict(Counter)
    current = read(folder, matrix)
    previous = read(before, matrix) if before else {}
    for key, rows in matrix.items():
        group = key.split("-")[-1]
        counts = result[group]
        counts["cases"] += 1
        digest, cells, markdown = current[key]
        if previous:
            old_digest, old_cells, old_markdown = previous[key]
            if digest != old_digest:
                raise ValueError("Inputs differ between runs")
            counts["markdown_changed"] += int(markdown != old_markdown)
            counts["cell_map_changed"] += int(cells != old_cells)
        if group in ("offset", "orphan"):
            continue
        gold = {(i, j): (text, 1, 1) for i, row in enumerate(rows) for j, text in enumerate(row)}
        counts["exact_tables"] += int(cells == gold)
        for (i, j), anchor in gold.items():
            if i and j and anchor[0]:
                counts["amounts"] += 1
                counts["exact_amounts_at_anchor"] += int(cells.get((i, j)) == anchor)
    return dict(input_sha256=INPUT_SHA, groups=result)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--score", type=Path)
    cli.add_argument("--before", type=Path)
    args = cli.parse_args()
    if args.score:
        print(json.dumps(report(args.score, args.before, verify(args.root)), indent=2))
    else:
        generate(args.root)
        verify(args.root)
