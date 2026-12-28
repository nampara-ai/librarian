"""Generate and verify a locked schedules corpus. Supply named arms to score records."""

import argparse
import json
import re
import sys
from collections import Counter
from dataclasses import dataclass
from itertools import combinations
from pathlib import Path

import pymupdf
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "record_challenge"))

import assess
from create import cents, sha
from run import checked, digest, execute
from verify import check_files, check_reference, oracle

HERE = Path(__file__).resolve().parent
STYLES = {
    "sans": ("Helvetica", "Helvetica-Bold", 10, "open"),
    "serif": ("Times-Roman", "Times-Bold", 11, "rules"),
    "fixed": ("Courier", "Courier-Bold", 9, "grid"),
}
LINES = {
    "Depot": ("Freight", "Fuel", "Tolls", "Rebates", "Storage", "Repairs", "Insurance", "Leases"),
    "Office": ("Payroll", "Audit fees", "Postage", "Adjustments", "Rent", "Travel", "Supplies"),
    "Grants": ("Training", "Research", "Housing", "Refunds", "Clinics", "Pensions"),
}
YEARS = ("2025", "2024")
EARLIER = ("2023", "2022")
TERMS = ("Spring", "Summer", "Fall")
MONTHS = ("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug")
SIZE = (900, 630)


@dataclass(frozen=True)
class Schedule:
    x: int
    y: int
    width: int
    title: str
    ledger: str
    periods: tuple = YEARS
    pitch: int = 24
    groups: tuple = ()
    gutter: int = 0


def plans():
    a = Schedule(38, 126, 390, "Rail expenses", "Depot")
    b = Schedule(472, 126, 390, "Administration", "Office")
    return {
        "parallel": [a, b],
        "twins": [a, Schedule(472, 126, 390, "Road expenses", "Depot")],
        "past": [a, Schedule(472, 126, 390, "Closed accounts", "Office", EARLIER)],
        "near": [
            Schedule(35, 126, 409, "District support", "Grants", TERMS),
            Schedule(456, 126, 409, "Distribution", "Depot", TERMS),
        ],
        "staggered": [a, Schedule(472, 167, 390, "Operations", "Office", TERMS, 28)],
        "shift": [a, Schedule(472, 150, 390, "Loans", "Grants", EARLIER)],
        "uneven": [
            Schedule(42, 110, 506, "Rail service", "Depot", MONTHS[:4], 30),
            Schedule(590, 164, 270, "Head office", "Office", YEARS, 20),
        ],
        "triptych": [
            Schedule(22, 106, 266, "East", "Grants", YEARS, 21),
            Schedule(317, 106, 266, "Central", "Office", YEARS, 21),
            Schedule(612, 106, 266, "West", "Depot", EARLIER, 21),
        ],
        "vertical": [
            Schedule(70, 86, 760, "Paid", "Depot", MONTHS, 20),
            Schedule(70, 356, 760, "Accrued", "Office", MONTHS, 20),
        ],
        "composite": [
            Schedule(38, 86, 824, "Full service", "Depot", MONTHS, 19),
            Schedule(38, 360, 390, "Training", "Grants", YEARS, 21),
            Schedule(472, 360, 390, "Support", "Office", YEARS, 21),
        ],
        "wide": [Schedule(38, 126, 824, "Operating costs", "Depot", MONTHS)],
        "two_years": [Schedule(38, 126, 824, "Programs", "Grants", TERMS * 2, 26, YEARS)],
        "aisle": [Schedule(38, 126, 824, "Operating costs", "Depot", MONTHS, 24, (), 67)],
        "divisions": [
            Schedule(
                38,
                126,
                824,
                "Regional costs",
                "Office",
                YEARS * 3,
                24,
                ("Harbor", "Inland", "Mountain"),
            )
        ],
        "narrow": [Schedule(70, 126, 310, "General fund", "Office")],
        "one_year": [Schedule(70, 126, 255, "Service grants", "Grants", ("2025",), 28)],
        "annotated": [Schedule(70, 126, 365, "General fund", "Office")],
        "comparison": [Schedule(70, 126, 760, "Commitments", "Grants", YEARS + EARLIER, 31)],
        "memo": [],
        "letters": [],
    }


def design(case, schedules):
    cells, tables = [], []
    notes = [(36, 35, "Finance committee     Annual expenditure review", True)]
    for t, s in enumerate(schedules):
        notes.append((s.x, s.y - 17, s.title, True))
        labels = (*LINES[s.ledger], "Total")
        n = len(s.periods)
        depth = 1 + bool(s.groups)
        rows = depth + len(labels)
        stub = max(106, min(155, s.width // 3))
        interval = (s.width - stub - s.gutter) / n
        xs = [s.x] + [
            s.x + stub + j * interval + (s.gutter if j > n // 2 else 0) for j in range(n + 1)
        ]
        ys = [s.y + s.pitch * i for i in range(rows + 1)]
        tables.append(dict(box=[s.x, s.y, xs[-1], ys[-1]], rows=rows, cols=n + 1, depth=depth))

        def add(r, c, text, cs=1, *, t=t, xs=xs, ys=ys, **props):
            cells.append(
                dict(
                    t=t,
                    r=r,
                    c=c,
                    rs=1,
                    cs=cs,
                    text=text,
                    box=[xs[c], ys[r], xs[c + cs], ys[r + 1]],
                    **props,
                )
            )
            return len(cells) - 1

        heads = [[] for _ in s.periods]
        if s.groups:
            add(0, 0, "")
            span = n // len(s.groups)
            for h, group in enumerate(s.groups):
                idx = add(0, 1 + h * span, group, span)
                for col in heads[h * span : (h + 1) * span]:
                    col.append(idx)
        add(depth - 1, 0, "Category")
        for j, period in enumerate(s.periods):
            heads[j].append(add(depth - 1, j + 1, period))
        sums = [0] * n
        for i, label in enumerate(labels):
            r = i + depth
            ref = add(r, 0, label)
            for j in range(n):
                total = label == "Total"
                value = sums[j]
                if not total:
                    value = 25223 + (32121 * (i + 1) + 8171 * j + 9335 * t) % 179153
                    if i == 3:
                        value = -value
                    if i == 1 and j == 0:
                        value = 78500
                    sums[j] += value
                raw = f"{abs(value) // 100:,}.{abs(value) % 100:02d}"
                add(
                    r,
                    j + 1,
                    raw if value >= 0 else f"({raw})",
                    label=ref,
                    heads=heads[j],
                    decimal=cents(value),
                    subtotal=total,
                )
    if case == "annotated":
        notes.extend(
            [
                (477, 153, "Accounting policy", True),
                (477, 180, "The office reimbursed travel after March 2025.", False),
                (477, 197, "Receipts below 75.00 need approval from a supervisor.", False),
                (70, 362, "Note 1. The adjustment includes a credit of 785.00.", False),
            ]
        )
    if case == "comparison":
        notes.append(
            (70, 395, "Amounts include advances of 2,100.00 in 2024 and 925.00 in 2023.", False)
        )
    if case == "memo":
        for i, line in enumerate(
            (
                "The board released 785.00 for dispatch expenses on 14 May 2025.",
                "Accounts payable cleared a further 1,600.00 in June.",
                "The treasurer expects a refund of 220.00 in August.",
                "The audit starts on 12 September 2025.",
            )
        ):
            notes.append((76, 152 + i * 24, line, False))
    if case == "letters":
        for x, title, lines in (
            (
                52,
                "Controller",
                (
                    "The first grant closed in 2023.",
                    "Its balance of 930.00 carried forward.",
                    "The district will repay 500.00 in May.",
                ),
            ),
            (
                475,
                "Secretary",
                (
                    "We received 12 bids in 2024.",
                    "Invoices include 785.00 for shipping.",
                    "The award runs through 2026.",
                ),
            ),
        ):
            notes.append((x, 126, title, True))
            notes.extend((x, 158 + i * 17, line, False) for i, line in enumerate(lines))
    return dict(cells=cells, tables=tables, notes=notes)


def render(d, style, path):
    plain, bold, size, mode = STYLES[style]
    pdf = Canvas(str(path), pagesize=SIZE, bottomup=0, invariant=1, pageCompression=0)
    pdf.setLineWidth(0.45)
    pdf.setStrokeGray(0.55)
    for x, y, text, heavy in d["notes"]:
        pdf.setFont(bold if heavy else plain, size + heavy)
        pdf.drawString(x, y, text)
    for c in d["cells"]:
        left, top, right, bottom = c["box"]
        table = d["tables"][c["t"]]
        grouped = c["cs"] > 1
        if mode == "grid":
            pdf.rect(left, top, right - left, bottom - top)
        if mode == "rules" and c["c"] == 0 and c["r"] in (table["depth"], table["rows"] - 1):
            pdf.line(left, top, table["box"][2], top)
        heavy = c["r"] < table["depth"] or c["r"] == table["rows"] - 1
        font = bold if heavy else plain
        text = c["text"]
        width = stringWidth(text, font, size)
        checked(width + 9 <= right - left, f"Cell overflow {text}")
        pdf.setFont(font, size)
        x = left + 5 if not c["c"] else (left + right - width) / 2 if grouped else right - 5 - width
        pdf.drawString(x, (top + bottom) / 2 + size * 0.33, text)
    pdf.showPage()
    pdf.save()


def generate(folder):
    (folder / "pdfs").mkdir(parents=True)
    designs, pages = {}, {}
    for case, schedules in plans().items():
        d = designs[case] = design(case, schedules)
        for style in STYLES:
            key = sha(f"{case}:{style}".encode())[:12]
            pdf = folder / "pdfs" / (key + ".pdf")
            render(d, style, pdf)
            pages[key] = dict(case=case, paint=style, pdf=digest(pdf))
    raw = json.dumps(
        dict(designs=designs, pages=pages), sort_keys=True, separators=(",", ":")
    ).encode()
    (folder / "truth.json").write_bytes(raw)


def aggregate(results):
    # The shared scorer checks pairing against the render set of its original study.
    previous = assess.PAINTS
    try:
        assess.PAINTS = tuple(STYLES)
        return assess.aggregate(results)
    finally:
        assess.PAINTS = previous


def verify(folder, expected):
    checked(__debug__, "Reference assertions are disabled")
    truth = check_files(folder, expected)
    ideal = {}
    for case, d in truth["designs"].items():
        check_reference(d)
        counts, states = ideal[case] = assess.evaluate(d, *oracle(d))
        checked(
            counts["targets"] == counts["exact"] == counts["exact_at_address"]
            and counts["printed_cells"] == counts["exact_cells"]
            and counts["totals_targets"] == counts["totals_exact_with_role"],
            "Ideal records failed",
        )
    d = truth["designs"]["twins"]
    words, tables = oracle(d)
    a, b = (t["records"][1]["cells"][0] for t in tables)
    checked(a["text"] == b["text"], "Expected identical labels")
    a["words"], b["words"] = b["words"], a["words"]
    checked(assess.evaluate(d, words, tables)[0]["wrong_owner"] == 4, "Cross-schedule swap missed")
    pages = {}
    for key, meta in truth["pages"].items():
        case = meta["case"]
        d = truth["designs"][case]
        with pymupdf.open(folder / "pdfs" / (key + ".pdf")) as pdf:
            checked(len(pdf) == 1, "Wrong page count")
            source = pdf[0].get_text("words")
        boxes = [dict(bbox=dict(x=x, y=y, w=r - x, h=b - y)) for x, y, r, b, *_ in source]
        owners = assess.identify(d["cells"], boxes)
        actual = Counter((idx, w[4]) for idx, w in zip(owners, source, strict=True))
        wanted = Counter((i, w) for i, c in enumerate(d["cells"]) for w in c["text"].split())
        wanted.update((-1, w) for _, _, text, _ in d["notes"] for w in text.split())
        checked(actual == wanted, f"Source mismatch in {case}: {actual - wanted} {wanted - actual}")
        pages[key] = case, meta["paint"], *ideal[case]
    print("Preflight", dict(aggregate(pages)["all"]), flush=True)
    return truth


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
