"""Targeted development diagnostic for consecutive statements on continuous columns."""

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

import pymupdf
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "record_challenge"))

from assess import compare, evaluate, identify  # noqa: E402
from create import cents  # noqa: E402
from run import checked, digest, execute  # noqa: E402
from verify import check_files, check_reference, oracle  # noqa: E402

LABELS = (
    "Paving",
    "Bridges",
    "Survey",
    "Drainage",
    "Signals",
    "Fencing",
    "Lighting",
    "Patrol",
    "Salting",
    "Mowing",
    "Repairs",
    "Towing",
)
MONTHS = ("Jan", "Feb", "Mar", "Apr", "May", "Jun")
STYLES = (("Helvetica", 10, 16), ("Times-Roman", 11, 20))


def draw(file, n, groups, paired, style):
    font, size, pitch = style
    start, stub, width = 40, 152, 76
    right = stub + n * width
    pdf = Canvas(str(file), pagesize=(right + start, 440), bottomup=0, invariant=1)
    pdf.setLineWidth(0.5)
    pdf.setFont(font, size)
    cells, tables = [], []
    y = 40
    for t in range(1 + paired):
        depth = 1 + t
        rows = depth + (6 if paired else 12)
        tables.append(dict(rows=rows, cols=n + 1, depth=depth))
        heads = [[] for _ in range(n)]
        for r in range(rows):
            boundary = (t and r == 0) or (not paired and r == 7)
            if boundary or r == depth or (not paired and r == 9):
                pdf.line(start, y, right, y)
            if (t and r == 0) or (not paired and r == 7):
                for j in range(groups):
                    edge = stub + j * width * n / groups
                    pdf.line(edge + 2, y + pitch, edge + width * n / groups - 2, y + pitch)
            if r < depth - 1:
                texts = ["", *("Service contracts", "Emergency work")[:groups]]
            elif r == depth - 1:
                texts = [
                    "Maintenance" if t else "Construction",
                    *MONTHS[: n // groups if t else n] * (groups if t else 1),
                ]
            else:
                i = r - depth + 6 * t
                amounts = [
                    (101321 + 9017 * i + 5009 * j) * (-1 if (i + j) % 5 == 2 else 1)
                    for j in range(n)
                ]
                texts = [
                    LABELS[i],
                    *(f"({-v / 100:,.2f})" if v < 0 else f"{v / 100:,.2f}" for v in amounts),
                ]
            span = n // groups if r < depth - 1 else 1
            label = len(cells)
            for j, text in enumerate(texts):
                c = (j - 1) * span + 1 if j else 0
                x = stub + (c - 1) * width if j else start
                end = x + span * width if j else stub
                cell = dict(
                    t=t, r=r, c=c, cs=span if j else 1, rs=1, text=text, box=[x, y, end, y + pitch]
                )
                if j and r < depth:
                    for path in heads[c - 1 : c - 1 + span]:
                        path.append(len(cells))
                elif j:
                    cell.update(
                        label=label,
                        heads=heads[j - 1],
                        decimal=cents(amounts[j - 1]),
                        subtotal=False,
                    )
                cells.append(cell)
                w = stringWidth(text, font, size)
                checked(w + 8 < end - x, "Cell overflow")
                left = x + 4 if not j else (x + end - w) / 2 if span > 1 else end - 4 - w
                pdf.drawString(left, y + pitch / 2 + size * 0.33, text)
            y += pitch
    pdf.showPage()
    pdf.save()
    return dict(cells=cells, tables=tables)


def prepare(folder):
    (folder / "pdfs").mkdir(parents=True)
    designs, pages = {}, {}
    for n, groups in ((3, 1), (4, 1), (4, 2), (6, 2)):
        for paired in (False, True):
            case = f"{'pair' if paired else 'single'}_{n}_{groups}"
            for style in STYLES:
                name = case + "_" + style[0]
                path = folder / "pdfs" / (name + ".pdf")
                d = draw(path, n, groups, paired, style)
                check_reference(d)
                counts, _ = evaluate(d, *oracle(d))
                checked(counts["exact"] == 12 * n, "Oracle failed")
                with pymupdf.open(path) as pdf:
                    checked(len(pdf) == 1, "Wrong page count")
                    words = pdf[0].get_text("words")
                boxes = [dict(bbox=dict(x=x, y=y, w=a - x, h=b - y)) for x, y, a, b, *_ in words]
                observed = Counter(
                    (i, w[4]) for i, w in zip(identify(d["cells"], boxes), words, strict=True)
                )
                expected = Counter(
                    (i, w) for i, c in enumerate(d["cells"]) for w in c["text"].split()
                )
                checked(observed == expected, "Source mismatch")
                designs[name] = d
                pages[name] = dict(case=name, paint=style[0], pdf=digest(path))
    (folder / "truth.json").write_text(
        json.dumps(dict(designs=designs, pages=pages), sort_keys=True)
    )


def summarize(results):
    totals = {"paired": Counter(), "single": Counter()}
    for _, _, counts, _ in results.values():
        paired = counts["expected_tables"] == 2
        row = totals["paired" if paired else "single"]
        row.update(counts)
        row["correct_partition"] += int(
            not any(
                counts[k]
                for k in ("merged_tables", "split_tables", "absent_tables", "unmatched_tables")
            )
        )
    return totals


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--work", type=Path, required=True)
    p.add_argument("--pdfium", type=Path)
    p.add_argument("--arms", type=Path, nargs=2, metavar=("BASE", "CANDIDATE"))
    args = p.parse_args()
    checked(
        bool(args.pdfium) == bool(args.arms) and __debug__,
        "Use --arms with --pdfium and enable checks",
    )
    work = args.work.resolve()
    checked(
        not work.is_relative_to(HERE.parents[2]), "Use a fresh directory outside the repository"
    )
    work.mkdir(mode=0o700, parents=True)
    corpus = work / "corpus"
    prepare(corpus)
    lock = json.loads((HERE / "study.lock").read_text())
    for key, pin in lock["files"].items():
        checked(digest(HERE / key) == pin, f"Changed dependency {key}")
    truth = check_files(corpus, lock["truth"])
    print("Preflight passed", len(truth["pages"]), lock["truth"], flush=True)
    if not args.arms:
        return
    files = dict(
        base=args.arms[0].resolve(), candidate=args.arms[1].resolve(), pdfium=args.pdfium.resolve()
    )
    pins = {k: digest(f) for k, f in files.items()}
    report = dict(files=pins, study=digest(HERE / "study.lock"))
    results = {}
    for arm in ("base", "candidate"):
        results[arm], _ = execute(files[arm], files["pdfium"], work / arm, corpus, truth)
        check_files(corpus, lock["truth"])
        checked(pins == {k: digest(f) for k, f in files.items()}, "Changed executable")
        report[arm] = summarize(results[arm])
        print(arm, report[arm], flush=True)
    report["changes"] = compare(results["base"], results["candidate"])
    (work / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
