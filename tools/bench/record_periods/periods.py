"""Build and check the paired-period stress set. Supply named arms for a scored run."""

import argparse
import json
import re
import sys
from itertools import combinations, product
from pathlib import Path

import pymupdf
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "record_schedules"))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "record_challenge"))

import assess
from create import appearance, cents, sha
from run import checked, digest, execute
from schedules import aggregate, verify
from verify import check_files, oracle

HERE = Path(__file__).resolve().parent
FONTS = {
    "sans": ("Helvetica", "Helvetica-Bold", 10),
    "serif": ("Times-Roman", "Times-Bold", 10),
    "fixed": ("Courier", "Courier-Bold", 8),
}
REGIONS = ("North Coast", "Lake District", "High Plains", "South Coast")
QUARTERS = ("First quarter", "Second quarter")
LINES = ("Trail permits", "Guided walks", "Campsites", "Parking", "Refunds", "Total")


def schedule(d, x, y, title, groups, pair, aisle, leaves=("Q1", "Q2")):
    """Keep whitespace between groups outside the two-column spans."""
    t = len(d["tables"])
    depth = 2 if groups else 1
    rows = depth + len(LINES)
    n = len(leaves) * max(1, len(groups))
    pitch = 22
    width = 58
    start = x + 106
    cols = [(x, start)]
    for j in range(n):
        if j:
            start += pair if j % len(leaves) else aisle
        cols.append((start, start + width))
        start += width
    d["notes"].append((x, y - 12, title, True))
    box = [x, y, start, y + rows * pitch]
    d["tables"].append(dict(box=box, rows=rows, cols=n + 1, depth=depth))

    def cell(r, c, text, cs=1, **props):
        box = [cols[c][0], y + r * pitch, cols[c + cs - 1][1], y + (r + 1) * pitch]
        d["cells"].append(dict(t=t, r=r, c=c, rs=1, cs=cs, text=text, box=box, **props))
        return len(d["cells"]) - 1

    paths = [[] for _ in range(n)]
    if groups:
        cell(0, 0, "")
        for i, name in enumerate(groups):
            parent = cell(0, 2 * i + 1, name, 2)
            paths[2 * i].append(parent)
            paths[2 * i + 1].append(parent)
    cell(depth - 1, 0, "Receipts")
    for j, path in enumerate(paths):
        path.append(cell(depth - 1, j + 1, leaves[j % len(leaves)]))
    sums = [0] * n
    for i, label in enumerate(LINES):
        r = depth + i
        stub = cell(r, 0, label)
        total = label == "Total"
        for j, path in enumerate(paths):
            period = t * 4 + j
            amount = sums[j]
            if not total:
                amount = (178921 + 7381 * period + 33703 * i + 891 * period * i) % 247031 + 20149
                if label == "Refunds":
                    amount = -(amount // 7)
                sums[j] += amount
            cell(
                r,
                j + 1,
                appearance(amount, period),
                label=stub,
                heads=path,
                decimal=cents(amount),
                subtotal=total,
            )
    return start


def sheet():
    return dict(
        cells=[], tables=[], notes=[(40, 37, "County parks     2026 midyear review     USD", True)]
    )


def plans():
    for pair, aisle in product((0, 16), (4, 38)):
        for gap in (14, 84):
            d = sheet()
            right = schedule(d, 40, 98, "State parks", REGIONS[:2], pair, aisle)
            schedule(d, right + gap, 98, "City parks", REGIONS[:2], pair, aisle)
            yield f"parallel_{pair}_{aisle}_{gap}", d
        d = sheet()
        schedule(d, 40, 98, "All parks", REGIONS, pair, aisle)
        yield f"wide_{pair}_{aisle}", d
    for shift in (0, 22):
        d = sheet()
        right = schedule(d, 40, 98, "State parks", REGIONS[:2], 0, 38)
        schedule(d, right + 22, 98 + shift, "City parks", QUARTERS, 16, 4, ("Actual", "Budget"))
        yield f"mixed_{shift}", d
    d = sheet()
    right = schedule(d, 40, 98, "State parks", (), 0, 0)
    schedule(d, right + 84, 98, "City parks", (), 0, 0)
    yield "twins", d
    d = sheet()
    schedule(d, 40, 98, "All parks", (), 16, 0, ("Jan", "Feb", "Mar", "Apr", "May", "Jun"))
    yield "monthly", d
    for sections in (1, 2):
        d = sheet()
        for i in range(sections):
            x = 40 + i * 370
            d["notes"].extend(
                [
                    (x, 98, REGIONS[i], True),
                    (x, 126, f"The office issued {24 + i} refunds after the spring floods.", False),
                    (x, 145, f"The Q1 credit of ({372 + i}.50) posted in April.", False),
                    (x, 164, f"Q2 receipts include {1268 + i:,}.75 in trail permits.", False),
                ]
            )
        yield f"notice_{sections}", d


def render(d, paint, file):
    plain, bold, size = FONTS[paint]
    width = max([820] + [t["box"][2] + 40 for t in d["tables"]])
    pdf = Canvas(str(file), pagesize=(width, 360), bottomup=0, invariant=1, pageCompression=1)
    pdf.setStrokeGray(0.54)
    pdf.setLineWidth(0.45)
    for x, y, text, heavy in d["notes"]:
        pdf.setFont(bold if heavy else plain, size + 2 * heavy)
        pdf.drawString(x, y, text)
    for c in d["cells"]:
        table = d["tables"][c["t"]]
        left, top, right, bottom = c["box"]
        if paint != "sans":
            if c["cs"] == 2:
                pdf.line(left + 3, bottom, right - 3, bottom)
            if c["c"] == 0 and c["r"] in (table["depth"], table["rows"] - 1):
                pdf.line(left, top, table["box"][2], top)
        font = bold if c["r"] < table["depth"] or c["r"] == table["rows"] - 1 else plain
        text = c["text"]
        w = stringWidth(text, font, size)
        checked(w + 8 <= right - left, f"Cell overflow {text}")
        x = left + 4 if not c["c"] else (left + right - w) / 2 if c["cs"] == 2 else right - w - 4
        pdf.setFont(font, size)
        pdf.drawString(x, (top + bottom) / 2 + size / 3, text)
    pdf.showPage()
    pdf.save()


def generate(folder):
    (folder / "pdfs").mkdir(parents=True)
    designs, pages = {}, {}
    for case, d in plans():
        designs[case] = d
        amounts = [c["decimal"] for c in d["cells"] if "decimal" in c]
        checked(len(amounts) == len(set(amounts)), "Duplicate signed amount")
        for paint in FONTS:
            key = sha(f"parks:{case}:{paint}".encode())[:12]
            pdf = folder / "pdfs" / (key + ".pdf")
            render(d, paint, pdf)
            with pymupdf.open(pdf) as src:
                page = src[0]
                boxes = [pymupdf.Rect(w[:4]) for w in page.get_text("words")]
                for i, b in enumerate(boxes):
                    checked(
                        page.rect.contains(b) and not any(b.intersects(a) for a in boxes[:i]),
                        f"Word collision or clipping {case}/{paint}",
                    )
            pages[key] = dict(case=case, paint=paint, pdf=digest(pdf))
    checked(len({p["pdf"] for p in pages.values()}) == 54, "Incomplete period grid")
    raw = json.dumps(
        dict(designs=designs, pages=pages), sort_keys=True, separators=(",", ":")
    ).encode()
    (folder / "truth.json").write_bytes(raw)


def locked():
    raw = (HERE / "study.lock").read_bytes()
    study = json.loads(raw)
    for path, expected in study["files"].items():
        checked(digest(HERE / path) == expected, f"Experiment dependency changed: {path}")
    return study["truth"], sha(raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--work", type=Path, required=True, help="Fresh directory outside the checkout"
    )
    parser.add_argument("--arm", action="append", default=[], metavar="NAME=PATH")
    parser.add_argument("--pdfium", type=Path)
    args = parser.parse_args()
    checked(bool(args.arm) == bool(args.pdfium), "Use --pdfium together with --arm")
    expected, token = locked()
    work = args.work.resolve()
    checked(not work.is_relative_to(HERE.parents[2]), "Keep generated data outside the repository")
    work.mkdir(parents=True, mode=0o700)
    corpus = work / "corpus"
    generate(corpus)
    truth = verify(corpus, expected)
    # A text match cannot distinguish identical region names on adjacent schedules.
    d = truth["designs"]["parallel_0_4_14"]
    words, tables = oracle(d)
    a, b = (t["records"][0]["cells"][1] for t in tables)
    checked(a["text"] == b["text"], "Expected identical region names")
    a["words"], b["words"] = b["words"], a["words"]
    checked(assess.evaluate(d, words, tables)[0]["wrong_owner"] == 24, "Region swap missed")
    if not args.arm:
        return
    pdfium = args.pdfium.resolve(strict=True)
    binaries = {}
    for arm in args.arm:
        name, path = arm.split("=", 1)
        checked(
            re.fullmatch("[a-z][a-z0-9_]*", name) and name not in binaries and name != "corpus",
            "Invalid or repeated arm",
        )
        binaries[name] = Path(path).resolve(strict=True)
    files = {"_pdfium": pdfium, **binaries}
    hashes = {k: digest(p) for k, p in files.items()}
    pins = dict(lock_sha256=token, truth_sha256=expected, file_sha256=hashes, order=list(binaries))
    (work / "pins.json").write_text(json.dumps(pins, indent=2, sort_keys=True) + "\n")
    results, metrics = {}, {}
    for name, binary in binaries.items():
        results[name], details = execute(binary, pdfium, work / name, corpus, truth)
        check_files(corpus, expected)
        checked(locked() == (expected, token), "Lock changed")
        checked(hashes == {k: digest(p) for k, p in files.items()}, "Executable changed")
        metrics[name] = {**details, **aggregate(results[name])}
        print(name, dict(metrics[name]["all"]), flush=True)
    pairs = {
        f"{a}_to_{b}": assess.compare(results[a], results[b]) for a, b in combinations(binaries, 2)
    }
    report = {**pins, "arms": metrics, "pairs": pairs}
    (work / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
