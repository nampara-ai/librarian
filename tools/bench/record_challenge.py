"""Sealed sparse-ledger challenge. Keep all generated files in fresh scratch."""
import argparse
import json
import random
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas

LABELS = """
    Counsel fee|Renewal|Retainer transfer|Rent charge|Courier|Mailing|Travel advance|
    Copier|Transfer|Document retrieval|Subscriptions|Bank service|Interest|Hourly fees|
    Settlement funds|Consulting|Storage|Refund|Supplies|Escrow deposit|Expert services|
    Office repairs|Investigation|Travel expense|Service fee|Delivery|Filing fees|
    Telephone|Hosting|Process service|Overnight delivery|Client deposit|Insurance
"""
FONTS = (("Helvetica", "Helvetica-Bold"), ("Times-Roman", "Times-Bold"), ("Courier", "Courier-Bold"))
HEADINGS = (("Entry", "Debit", "Credit"), ("Description", "Paid out", "Received"),
            ("Expense", "Approved", "Pending", "Denied"), ("Item", "Office", "Field", "Online"))
LOCK = "baa97e145fab28f712c400faa251babc55ab930ba9ec48dafd62e216cd11517a"


def draw(path, n, group):
    rng = random.Random(22347 + n)  # noqa: S311 - deterministic fixture generation
    doc = Canvas(str(path), pagesize=(612, 792), invariant=1)
    body, bold = FONTS[n % len(FONTS)]
    size = rng.choice((9, 10, 11))
    stub = rng.randrange(182, 224)
    step = rng.choice((18, 20, 23, 26))
    top = rng.randrange(660, 724)
    x0, x1 = rng.randrange(28, 51), rng.randrange(553, 583)
    heading = HEADINGS[n % len(HEADINGS)]
    width = (x1 - x0 - stub) / (len(heading) - 1)
    edges = [x0] + [x0 + stub + j * width for j in range(len(heading))]
    count = rng.randint(10, 17)
    labels = rng.sample([t.strip() for t in LABELS.split("|")], count)
    first = rng.randint(2, count // 2 - 1)
    last = rng.randint(count // 2 + 1, count - 2)
    shift = {first: rng.choice((-0.5, 0.5))} if group == "offset" else {}
    if group == "opposing":
        shift = {first: -0.5, last: 0.5}
    empty = last if group in ("blank", "offset") else None
    unit = n % 5
    bottom = top - step * (count + 1)
    # Deliberately omit internal horizontal rules in the body.
    doc.setLineWidth(rng.choice((0.4, 0.6, 1.0)))
    for j, x in enumerate(edges):
        end = top - step * 2 if group == "partial" and j == 1 else bottom
        doc.line(x, top, x, end)
    for y in (top, top - step, bottom):
        doc.line(x0, y, x1, y)
    doc.setFont(bold, 14)
    doc.drawString(x0, top + 24, "Account activity")
    painting = []
    reference = []
    hold = []

    def put(row, col, text, delta=0.0):
        font = bold if row == 0 else body
        left, right = edges[col:col + 2]
        w = stringWidth(text, font, size)
        if w > right - left - 10:
            raise ValueError("Text overflow")
        xpos = (left + 5 if col == 0 else right - w - 6 if row else (left + right - w) / 2)
        y = top - step * (row + 0.5 + delta) - size * 0.33
        painting.append((col, row, xpos, y, font, text))

    for j, header in enumerate(heading):
        put(0, j, header)
    start = rng.randrange(len(heading) - 1)
    amounts = rng.sample(range(18, 79992), count)
    for i, label in enumerate(labels):
        if group == "wrapped":
            # Two-line descriptions in every entry are outside the challenge scope.
            put(i + 1, 0, "Cost of", -0.25)
            put(i + 1, 0, label, 0.25)
        else:
            put(i + 1, 0, label)
        if i == empty:
            continue
        j = 1 + ((start + i) % (len(heading) - 1))
        a = amounts[i]
        amount = (str(a), f"{a:,}", f"{a:,.2f}", f"${a / 100:,.2f}", f"{a / 100:.2f}")[unit]
        put(i + 1, j, amount, shift.get(i, 0.0))
        if i in shift or group == "wrapped":
            hold.append(amount)
        else:
            reference.append((label, heading[j], amount))
    if n % 7 in (1, 4):
        painting.sort()
    elif n % 7 in (2, 5):
        rng.shuffle(painting)
    for _, _, x, y, font, text in painting:
        doc.setFont(font, size)
        doc.drawString(x, y, text)
    doc.setFont(body, 8)
    doc.drawString(x0, bottom - 21, "For reconciliation with bank records.")
    doc.showPage()
    doc.save()
    return {"group": group, "reference": reference, "hold": hold,
            "source": blake3(path.read_bytes()).hexdigest()}


def generate(root):
    root.mkdir(parents=True)
    folder = root / "pdfs"
    folder.mkdir()
    answer = {}
    groups = ["normal"] * 10 + ["blank"] * 8 + ["offset"] * 6 + ["opposing"] * 6
    groups += ["partial"] * 3 + ["wrapped"] * 3
    for n, group in enumerate(groups):
        key = f"page-{n:02}"
        answer[key] = draw(folder / (key + ".pdf"), n, group)
    payload = json.dumps(answer, indent=2, sort_keys=True).encode()
    (root / "truth.json").write_bytes(payload)
    print("sha256", sha256(payload).hexdigest(), "pages", len(answer))


def link(words, label, header, amount):
    def source(indices):
        if not indices or any(type(i) is not int or not 0 <= i < len(words) for i in indices):
            raise ValueError("Bad source reference")
        return " ".join(words[i]["text"] for i in indices)

    return source(label), source(header), source([amount])


def ordinary(words, table):
    cells = {(c["row"], c["col"]): c for r in table["records"] for c in r["cells"]}
    headers = {c["col"]: c["header_cells"] for c in table["columns"]}
    for row in table["records"]:
        stub = cells.get((row["row"], row.get("label_col")), {})
        if not stub.get("words"):
            continue
        for cell in row["cells"]:
            j = cell["col"]
            if j == row["label_col"] or not headers.get(j) or len(cell.get("words", [])) != 1:
                continue
            header = cells[tuple(headers[j][-1])]
            if not header.get("words"):
                continue
            item = link(words, stub["words"], header["words"], cell["words"][0])
            if item == (stub["text"], header["text"], cell["text"]):
                yield item


def score(layout, answer, report):
    words = layout["pages"][0]["words"]
    expected = Counter(map(tuple, answer["reference"]))
    held = Counter(answer["hold"])
    # Values, labels and headings are unique within their respective page roles.
    values = Counter(t[2] for t in expected) + held
    if max(values.values()) != 1:
        raise ValueError("Nonunique amount")
    raw = Counter()
    links = Counter()
    unresolved = Counter()
    tables = report["tables"]
    result = Counter(pages=1, pages_with_tables=int(bool(tables)), eligible=sum(expected.values()),
                     must_abstain=sum(held.values()), tables=len(tables), bands=0)
    for table in tables:
        if table["page"] != 1:
            raise ValueError("Unexpected page number")
        raw.update(item for item in ordinary(words, table) if item[2] in values)
        band = table.get("band")
        if band is None:
            continue
        result["bands"] += 1
        for item in band["links"]:
            links[link(words, item["label"], item["header"], item["amount"])] += 1
        for i in band["unresolved"]:
            if type(i) is not int or not 0 <= i < len(words):
                raise ValueError("Bad unresolved word")
            unresolved[words[i]["text"]] += 1
    emitted = Counter()
    for item, count in links.items():
        emitted[item[2]] += count
    ordinary_exact = raw & expected
    band_exact = links & expected
    result["ordinary_exact"] = sum(ordinary_exact.values())
    result["ordinary_other"] = sum((raw - expected).values())
    result["band_emitted"] = sum(links.values())
    result["band_exact"] = sum(band_exact.values())
    result["band_wrong"] = sum((links - expected).values())
    result["band_already_exact"] = sum((band_exact & ordinary_exact).values())
    result["band_added"] = sum((band_exact - ordinary_exact).values())
    result["ordinary_only"] = sum((ordinary_exact - band_exact).values())
    result["union_oracle"] = sum(((links | raw) & expected).values())
    result["unresolved"] = sum(unresolved.values())
    result["abstentions_reported"] = sum((held & unresolved).values())
    result["disallowed_links"] = sum((held & emitted).values())
    result["duplicate_or_conflicting_amounts"] = sum((emitted + unresolved - values).values())
    result["all_band_links_and_abstentions"] = int(links == expected and unresolved == held)
    return result


def evaluate(args, answer):
    manifest = (args.layouts / "librarian-parse.jsonl").read_text().splitlines()
    events = [json.loads(s) for s in manifest]
    if len(events) != len(answer) or {e["name"] for e in events} != set(answer):
        raise ValueError("Incomplete manifest")
    totals = {k: Counter() for k in ("primary", "partial", "wrapped")}
    for event in events:
        key = event["name"]
        truth = answer[key]
        group = truth["group"] if truth["group"] in totals else "primary"
        if event["status"] != "parsed":
            totals[group].update(pages=1, parse_failure=1, eligible=len(truth["reference"]),
                                 must_abstain=len(truth["hold"]))
            continue
        status = event["result"]
        path = args.layouts / (key + ".layout.json")
        payload = path.read_bytes()
        digest = blake3(payload).hexdigest()
        layout = json.loads(payload)
        if layout["source_blake3"] != truth["source"] or digest != status["layout_blake3"]:
            raise ValueError("Layout mismatch")
        if status.get("kept") or status.get("note") or status["attempts"] != 1:
            raise ValueError("Degraded, reused or retried parse")
        cmd = [args.records, "records", path, "--expect-layout", digest, "--check-bands"]
        run = subprocess.run(cmd, check=True, capture_output=True, timeout=45)
        report = json.loads(run.stdout)
        if report["layout_blake3"] != digest or report["source_blake3"] != truth["source"]:
            raise ValueError("Report mismatch")
        totals[group].update(score(layout, truth, report))
    print(json.dumps(totals, indent=2, sort_keys=True))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("--layouts", type=Path)
    cli.add_argument("--records", type=Path)
    args = cli.parse_args()
    if bool(args.layouts) != bool(args.records):
        cli.error("Supply --layouts and --records together")
    if not args.layouts:
        generate(args.root)
    raw = (args.root / "truth.json").read_bytes()
    if sha256(raw).hexdigest() != LOCK:
        raise ValueError("Input drift. Check ReportLab, Python and zlib versions.")
    answers = json.loads(raw)
    for name, page in answers.items():
        data = (args.root / "pdfs" / (name + ".pdf")).read_bytes()
        if blake3(data).hexdigest() != page["source"]:
            raise ValueError("Source digest mismatch")
    if args.layouts:
        evaluate(args, answers)
