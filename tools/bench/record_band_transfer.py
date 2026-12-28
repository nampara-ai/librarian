"""Compare optional ledger observations on fixed native PDF controls.

Generate using Python 3.12, ReportLab 4.4.10, zlib 1.4, blake3 1.0.12.
The scorer uses the centers of the printed words and checks actual text.
It distinguishes repeated labels and amounts within a page. Missing tables
stay in the denominator. Output contains aggregate counts per condition.
"""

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

LOCK = {
    "guard": "bd94b06e3c1fce255989fde27f8c185200f042f4c1732ac38ba1f8c95d68e7fe",
    "shift": "4fb3cd21abe18afa7743696c41988cd37eb2d0f222263e673c5f6c574addfe9f",
    "balanced": "344bfa124952b33f31b42f7eba4af35f03c25b5f1665ec436d4a8b8ef733067e",
    "sides": "aad6a9977e465e3773ef551c22abecbcfb0ad705937c7186f034fe2dc0439407",
    "opens": "2968c8106958399894f520ef04220f220f367b0c8307f283ff8b2cec8e0c9510",
    "dev": "3e621dbf30603c4085f7192f85861555a010c1d9c909bc1d364cd9f25c54bcee",
    "reserved": "9ca67da79a8fba75a376c7a502e4aeccd67899258aac1b24507effd8eeaae0df",
}
CASES = (
    "intact",
    "stub",
    "interior",
    "header",
    "segments",
    "wrap",
    "offset",
    "crossing",
    "ambiguous",
)
ADDITIONAL = ("open", "stack", "stacked_total", "unframed")
NAMES = (
    ("Trust activity", "Account", "Debit", "Credit"),
    ("Stock on hand", "Stockroom", "Incoming", "Outgoing"),
    ("Fee reconciliation", "Item name", "Paid", "Due", "Pending"),
    ("Loss experience", "Risk class", "Retained", "Insured", "Excess"),
    ("Orders by branch", "Cost center", "Received", "Back order", "Damaged", "Returned"),
    ("Clearing statement", "Ledger", "Inflow", "Outflow"),
)
FONTS = (
    ("Helvetica", "Helvetica-Bold"),
    ("Times-Roman", "Times-Bold"),
    ("Courier", "Courier-Bold"),
)


def draw(path, case, k, reserved):
    rng = random.Random(347281 + 1000 * reserved + k)  # noqa: S311 - deterministic controls
    canvas = Canvas(str(path), pagesize=(612, 792), invariant=1)
    body, bold = FONTS[k % 3]
    title, *names = NAMES[k % 3 + 3 * reserved]
    rows = rng.randint(9, 14)
    size = rng.choice((8, 9, 10))
    left, right = rng.randint(24, 41), rng.randint(567, 590)
    stub = 182 if reserved else 166
    step = size + rng.randint(9, 14)
    wrap = case in ("wrap", "ambiguous")
    if wrap:
        step += 14
    stack = case in ("stack", "stacked_total")
    if stack:
        step += 8
    top = rng.randint(75, 120)
    bottom = top + (rows + 1) * step
    count = len(names) - 1
    width = (right - left - stub) / count
    edges = [left] + [left + stub + i * width for i in range(count + 1)]
    canvas.setLineWidth(rng.choice((0.4, 0.8, 1.0)))
    for j, x in enumerate(edges):
        if j in (0, len(edges) - 1):
            spans = [] if case in ADDITIONAL else [(top, bottom)]
        elif case == "segments":
            spans = [(y + 2, y + step - 2) for y in range(top, bottom, step)]
        elif (
            case == "header"
            or (case in ("stub", "offset") and j == 1)
            or (case in ("interior", "crossing") and j == 2)
        ):
            spans = [(top, top + step * (1 if case == "header" else rng.randint(2, 4)))]
        else:
            spans = [(top, bottom)]
        for start, end in spans:
            canvas.line(x, 792 - start, x, 792 - end)
    rules = range(top, bottom + 1, step) if case == "wrap" else (top, top + step, bottom)
    if case == "unframed":
        rules = [top, bottom]
    if case == "stacked_total":
        subtotal = 792 - bottom + step
        canvas.line(edges[1], subtotal, right, subtotal)
    for y in rules:
        canvas.line(left, 792 - y, right, 792 - y)
    canvas.setFont(bold, 12)
    canvas.drawString(left, 792 - top + 20, title)
    parts = []
    refs = []

    def put(i, j, text, dy=0.0, cross=False):
        a, b = edges[j : j + 2]
        font = body if i else bold
        w = stringWidth(text, font, size)
        x = (a + b - w) / 2 if not i else a + 6 if not j else b - 7 - w
        if w > b - a - 8:
            raise ValueError("Overfull fixture")
        if cross:
            x = b - w / 2
        y = top + (i + 0.5) * step + size * 0.32 + dy
        parts.append((x, 792 - y, font, text))
        return [text, x, x + w, y]

    headings = [[put(0, j, s, -size * 0.65 if stack and j else 0)] for j, s in enumerate(names)]
    if stack:
        for j in range(1, len(names)):
            headings[j].append(put(0, j, "Units", size * 0.65))
    labels = (
        ("Retainer", "Filing fee", "Refund", "Payment")
        if not reserved
        else ("North", "Central", "West", "South", "Central")
    )
    for i in range(1, rows + 1):
        label = labels[(i + k) % len(labels)]
        if wrap and (i % 2 or case == "ambiguous"):
            name = [put(i, 0, label, -size * 0.62), put(i, 0, "adjustment", size * 0.62)]
        else:
            name = [put(i, 0, label)]
        if i == rows - 1 and k % 2 and case != "ambiguous":
            continue
        j = 1 + (i + k) % count
        if case == "crossing" and i == 5:
            j = 1
        displaced = case == "offset" and i == 4
        crossing = case == "crossing" and i == 5
        amount = ("1,225", "1,225", "87.50", "524.00", "1,950.00")[(i * 3 + k) % 5]
        if reserved and i % 4 == 1:
            amount = "(" + amount + ")"
        val = put(i, j, amount, step / 2 if displaced else 0, crossing)
        hold = (
            displaced
            or crossing
            or case in ("ambiguous", "unframed")
            or (case == "stacked_total" and i == rows)
        )
        refs.append([name, headings[j] if case in ADDITIONAL else headings[j][0], val, hold])
    if k % 2:
        rng.shuffle(parts)
    for x, y, font, text in parts:
        canvas.setFont(font, size)
        canvas.drawString(x, y, text)
    canvas.showPage()
    canvas.save()
    return dict(case=case, source=blake3(path.read_bytes()).hexdigest(), targets=refs)


STYLES = ("intact", "open", "partial", "early", "late")
HAZARDS = ("totals", "duplicate", "between", "offset", "remap")
ACCOUNTS = (
    "Revenues",
    "Sales",
    "Returns",
    "Transfer",
    "Writeoff",
    "Disposal",
    "Adjustment",
    "Liability",
    "Fees",
    "Costs",
    "Refund",
    "Capital",
)


def guard_page(dest, style, mode, k, group):
    """Independent fault probes. The balanced group reconciles actual sums."""
    c = Canvas(str(dest), pagesize=(612, 792), invariant=1)
    c.setLineWidth(0.5)
    top, step, rows, left, stub, mid, right = {
        "guard": (650, 25, 10, 60, 300, 425, 550),
        "shift": (685, 20, 12, 80, 281, 399, 536),
        "balanced": (709, 23, 11, 43, 275, 412, 561),
    }[group]
    bottom = top - step * (1 + rows)
    for x in [left, stub, mid, right]:
        if x in (left, right) and style == "open":
            continue
        start, end = top, bottom
        if x == mid:
            if style == "partial":
                end = top - step
            if style == "late":
                start = top - step
            if style == "early":
                end = top - step * 0.25
        c.line(x, start, x, end)
        if mode == "remap" and x == mid:
            c.line(x + 20, top - step, x + 20, bottom)
    for y in (top, top - step, bottom):
        c.line(left, y, right, y)
    if mode == "totals":
        c.line(stub, bottom + step, right, bottom + step)

    def place(x, y, text, font):
        return [text, x, x + stringWidth(text, font, 10), 792 - y]

    headings = []
    heading_font = "Times-Bold" if k else "Helvetica-Bold"
    c.setFont(heading_font, 10)
    for x, label in ((left + 8, "Particulars"), (stub + 45, "Debit"), (mid + 45, "Credit")):
        c.drawString(x, top - step * 0.5 - 3.5, label)
        headings.append(place(x, top - step * 0.5 - 3.5, label, heading_font))
    body = "Times-Roman" if k else "Helvetica"
    c.setFont(body, 10)
    refs = []
    sums = [0, 0]
    for row in range(1, rows + 1):
        y = top - step * (row + 0.5) - 3.5
        label = ACCOUNTS[row - 1]
        c.drawString(left + 8, y, label)
        name = [place(left + 8, y, label, body)]
        side = row % 2
        x = (mid, right)[side]
        # The first two groups use sentinel amounts to isolate geometry.
        if row == rows and mode == "totals":
            for j, end in enumerate((mid, right)):
                text = str(sums[j]) if group == "balanced" else "9660"
                c.drawRightString(end - 9, y, text)
                value = place(end - 9 - stringWidth(text, body, 10), y, text, body)
                refs.append([name, headings[j + 1], value, True])
            continue
        if row == 6 and mode == "between":
            text = "1234"
            c.drawCentredString(mid, y, text)
            value = place(mid - stringWidth(text, body, 10) / 2, y, text, body)
            refs.append([name, headings[side + 1], value, True])
            continue
        hold = row == 6 and mode in ("duplicate", "offset")
        if hold and mode == "duplicate":
            entries = [(x - 50, "4388"), (x - 9, "4466")]
        elif hold:
            entries = [(x - 9, "6142")]
            y -= step / 2
        else:
            index = (row + 1) // 2 if group == "balanced" else row
            entries = [(x - 9, str(1000 + 21 * index))]
        for end, text in entries:
            c.drawRightString(end, y, text)
            sums[side] += int(text)
            value = place(end - stringWidth(text, body, 10), y, text, body)
            refs.append([name, headings[side + 1], value, hold])
    if group == "balanced" and sums[0] != sums[1]:
        raise ValueError("Unbalanced probe")
    c.showPage()
    c.save()
    return dict(case=style + "-" + mode, source=blake3(dest.read_bytes()).hexdigest(), targets=refs)


def generate(root, split):
    pdf = root / "pdfs"
    pdf.mkdir(parents=True)
    truth = {}
    if split in ("guard", "shift", "balanced"):
        for style in STYLES:
            for mode in ("totals",) if split == "balanced" else HAZARDS:
                for k in (0, 1):
                    stem = f"{style}-{mode}-{k}"
                    truth[stem] = guard_page(pdf / (stem + ".pdf"), style, mode, k, split)
    else:
        reserved = split in ("reserved", "opens")
        for case in ADDITIONAL if split in ("sides", "opens") else CASES:
            for k in range(9 if reserved else 4):
                stem = f"{case}-{k}"
                truth[stem] = draw(pdf / (stem + ".pdf"), case, k, reserved)
    (root / "truth.json").write_text(json.dumps(truth, sort_keys=True))


def measure(report, words, ref):
    def ids(p):
        text, x1, x2, baseline = p
        selected = []
        for i, word in enumerate(words):
            box = word["bbox"]
            cx = box["x"] + 0.5 * box["w"]
            if x1 < cx < x2 and abs(word["baseline"] - baseline) < 0.5:
                selected.append((cx, i))
        found = tuple(i for _, i in sorted(selected))
        if " ".join(words[i]["text"] for i in found) != text:
            raise ValueError("Source-word locations require inspection")
        return found

    expected, withheld, output, unresolved = Counter(), Counter(), Counter(), Counter()
    for label, heading, value, hold in ref:
        (i,) = ids(value)
        if hold:
            withheld[i] += 1
        else:
            head = heading if isinstance(heading[0], list) else [heading]
            key = (
                tuple(w for line in label for w in ids(line)),
                tuple(w for line in head for w in ids(line)),
                i,
            )
            expected[key] += 1
    bands = 0
    for table in report["tables"]:
        if band := table.get("band"):
            bands += 1
            for item in band["links"]:
                output[tuple(item["label"]), tuple(item["header"]), item["amount"]] += 1
            unresolved.update(band["unresolved"])
    linked = Counter()
    for (_, _, i), n in output.items():
        linked[i] += n
    return Counter(
        correct=(expected & output).total(),
        wrong=(output - expected).total(),
        exact_pages=int(expected == output and withheld == unresolved),
        observed=bands,
        declined=(unresolved & withheld).total(),
        unsafe=(linked & withheld).total(),
        duplicated=(linked + unresolved - Counter({i: 1 for i in linked | unresolved})).total(),
    ), expected & output


def evaluate(args, truth):
    folder = args.root / "layouts"
    events = [
        json.loads(line) for line in (folder / "librarian-parse.jsonl").read_text().splitlines()
    ]
    if len(events) != len(truth) or {e["name"] for e in events} != set(truth):
        raise ValueError("Incomplete run")
    result = {rec["case"]: Counter() for rec in truth.values()}
    for event in events:
        key = event["name"]
        data = truth[key]
        counts = result[data["case"]]
        held = sum(row[-1] for row in data["targets"])
        counts.update(pages=1, required=len(data["targets"]) - held, held=held)
        if event["status"] != "parsed":
            counts.update(refused=1)
            continue
        receipt = event["result"]
        path = folder / (key + ".layout.json")
        raw = path.read_bytes()
        source = json.loads(raw)
        digest = blake3(raw).hexdigest()
        if (
            digest != receipt["layout_blake3"]
            or source["source_blake3"] != data["source"]
            or receipt.get("note")
            or receipt.get("already_parsed")
            or receipt["attempts"] != 1
        ):
            raise ValueError("Unexpected parse")
        original = {e["id"]: e["cells"] for e in source["document"]["elements"] if e.get("cells")}
        counts.update(detected=int(bool(original)))
        outputs = []
        for tag, exe in zip(("before", "after"), args.pair, strict=True):
            cmd = [exe, "records", path, "--expect-layout", digest, "--check-bands"]
            call = subprocess.run(cmd, capture_output=True, check=True, timeout=45)  # noqa: S603
            report = json.loads(call.stdout)
            if report["layout_blake3"] != digest or report["source_blake3"] != data["source"]:
                raise ValueError("Wrong input digest")
            if {t["element"] for t in report["tables"] if t["records"]} != set(original):
                raise ValueError("Table coverage changed")
            for t in report["tables"]:
                cells = [c for r in t["records"] for c in r["cells"]]
                if sorted(cells, key=anchor) != sorted(original[t["element"]], key=anchor):
                    raise ValueError("Changed source cell")
                words = {i for c in cells for i in c.get("words", [])}
                band = t.get("band", {})
                used = list(band.get("unresolved", []))
                for link in band.get("links", []):
                    used.extend([link["amount"], *link["header"], *link["label"]])
                if not set(used) <= words:
                    raise ValueError("Unowned word in alternate reading")
            stats, links = measure(report, source["pages"][0]["words"], data["targets"])
            counts.update({tag + "_" + k: v for k, v in stats.items()})
            outputs.append(links)
        old, new = outputs
        counts.update(lost_correct=(old - new).total(), gained_correct=(new - old).total())
    print(json.dumps(result, indent=2, sort_keys=True))


def anchor(cell):
    return cell["row"], cell["col"]


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("split", choices=tuple(LOCK))
    cli.add_argument("--pair", nargs=2, type=Path, metavar=("BASE", "CANDIDATE"))
    args = cli.parse_args()
    if not args.pair:
        generate(args.root, args.split)
    payload = (args.root / "truth.json").read_bytes()
    if sha256(payload).hexdigest() != LOCK[args.split]:
        raise ValueError(sha256(payload).hexdigest())
    truth = json.loads(payload)
    for name, expected in truth.items():
        if (
            blake3((args.root / "pdfs" / (name + ".pdf")).read_bytes()).hexdigest()
            != expected["source"]
        ):
            raise ValueError("Input drift")
    if args.pair:
        evaluate(args, truth)
