"""Prepare and score public SEC financial table excerpts. See review/records/EXTERNAL.md."""
import argparse
import json
import re
import subprocess
import unicodedata
from collections import Counter, defaultdict
from datetime import datetime
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from lxml import etree
from openpyxl import load_workbook

BASE = "https://www.sec.gov/Archives/edgar/data/"
# The printed amount stays in its displayed unit. Scale only selects the reference.
SCALE = "6"
WORKBOOK_UNIT = {"6": "$inmillions", "3": "$inthousands"}
GROUPS = {"dev": ["aapl"], "issuers": ["amzn", "goog", "meta", "tsla"], "layouts": ["msft", "nvda"]}
# Relative URL, original HTML and SEC Financial_Report.xlsx digests.
INPUTS = {
    "aapl": (
        "320193/000032019324000123/aapl-20240928.htm",
        "84f7e65bb196052f054346f9379feba759a1ef2ee394e06c8ca688b09010b264",
        "8166027e8f3096e2deffb681de0616dd07382d717110acdb13cfb5cee8d90758",
    ),
    "amzn": (
        "1018724/000101872425000004/amzn-20241231.htm",
        "a82eefc7c4fccebeb3adcbcaae98e119fd2cbfea2f86ef0ea269be9070dda7f4",
        "27ad99b384e3ebc84dddffa9173e785c363f7e7351011047519135b95fbe90ec",
    ),
    "goog": (
        "1652044/000165204425000014/goog-20241231.htm",
        "aaddfd3734098d26ea0ccdf7abde0afad6d93dafbf1fb7b842c6d519f579a64f",
        "a6fc52da3c631ceb1113baa77f3c524406073589eaad82e5c11beebb95403779",
    ),
    "meta": (
        "1326801/000132680125000017/meta-20241231.htm",
        "8dfbcd75bf6175784bcd3bbbf020e16c4a9dee36c4c28d88fc9b0f3febde330a",
        "17379418ee54e23c0ff00a3bb4a32082867a3b561779f33969928855dfc91166",
    ),
    "msft": (
        "789019/000095017024087843/msft-20240630.htm",
        "6f6caa8964a0a24a4a8d3b4508cc2d534608c68f323c5fb2427be52aabd606cb",
        "58e54b14ca6280f4d5264c0569090f437000502ff20267e90593930757536f80",
    ),
    "nvda": (
        "1045810/000104581024000029/nvda-20240128.htm",
        "2f6d8edb6d03d667c203119a5660327f66e8ce175f1c6f3621185e9b4c858fde",
        "3c1e2ff77eda4f003d0d4babd2d1b38e996514e1170ccc41e9f32e9de3d25b8f",
    ),
    "tsla": (
        "1318605/000162828025003063/tsla-20241231.htm",
        "89241cdbf6dbea1c8b1c1ec5278ec914e4440154a677a9cc722946834360a6b7",
        "80225aa03c11e7e34c0d204e40d8583e5f3b128f89f3b9995858955b66925ad3",
    ),
}

# Hash the expected facts and the ordered standalone inputs.
LOCK = {
    "dev": "4489b456fbca94072f5e17360801f94afc868e76ca2ee871f11d5d1025c0ea6d",
    "issuers": "38b98dd0e29146c1bfe647cec5465c3956c123b8fe544d29e635225120b2c93f",
    "layouts": "ec5a0baf59c3f8d10d2d96baf43b9b511fac3551fb47354ef617838b9fda2cad",
}

YEAR = re.compile(r"(?<![0-9])(?:19|20)[0-9]{2}(?![0-9])")
NUMBER = re.compile(r"(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.[0-9]+)?")


def norm(text):
    """Ignore typography, case and whitespace. Keep punctuation and all digits."""
    return "".join(unicodedata.normalize("NFKC", str(text or "")).casefold().split()).replace("−", "-")


def visible(node):
    return norm("".join(node.itertext()))


def money(value):
    text = value.removeprefix("$")
    negative = text.startswith("-") or (text.startswith("(") and text.endswith(")"))
    if text.startswith("(") and text.endswith(")"):
        text = text[1:-1]
    else:
        text = text.removeprefix("-")
    text = text.removeprefix("$")
    if NUMBER.fullmatch(text):
        return Decimal(text.replace(",", "")) * (-1 if negative else 1)
    return None


def displayed(row, index):
    """Read a possible split accounting sign from neighboring physical cells."""
    text = row[index]
    if index > 0 and row[index - 1] in {"(", "($", "$("}:
        text = "(" + text
    if index + 1 < len(row) and row[index + 1] == ")":
        text += ")"
    return money(text)


def worksheet_keys(path):
    """Rows in USD sheets with the selected scale and explicit period columns."""
    keys = set()
    workbook = load_workbook(path, read_only=True, data_only=True)
    try:
        for sheet in workbook:
            dates = {}
            for n, row in enumerate(sheet.values):
                if n == 0 and WORKBOOK_UNIT[SCALE] not in norm(row[0]):
                    break
                for i, value in enumerate(row[1:], 1):
                    if n < 4 and isinstance(value, str):
                        try:
                            dates[i] = datetime.strptime(value.replace(".", ""), "%b %d, %Y").date().isoformat()
                        except ValueError:
                            continue
                    if i in dates and row[0] and isinstance(value, (float, int)):
                        keys.add((norm(row[0]), dates[i], Decimal(str(value))))
    finally:
        workbook.close()
    return keys


def rows_of(table):
    """Keep the original row structure and absolute column intervals."""
    rows = []
    for tr in table.iter("{*}tr"):
        cells, start = [], 0
        for c in tr:
            if not isinstance(c.tag, str) or etree.QName(c).localname not in ("td", "th"):
                continue
            width = int(c.get("colspan", 1))
            if int(c.get("rowspan", 1)) != 1 or width < 1:
                return []
            cells.append((start, start + width, visible(c), list(c.iter("{*}nonFraction"))))
            start += width
        if any(text for _, _, text, _ in cells):
            rows.append(cells)
    return rows


def reference(rows, dates, usd, workbook, excluded):
    # Only year columns that can be unambiguously traced to the fiscal context.
    head = []
    facts = []
    section = ""
    seen_data = False
    for row_number, row in enumerate(rows):
        texts = [c[2] for c in row]
        label = texts[0]
        if not any(c[3] for c in row):
            if label and not any(texts[1:]):
                section = label
            elif not seen_data:
                head.extend((a, b, t) for a, b, t, _ in row if t)
            continue
        seen_data = True
        for idx, (start, end, _, tags) in enumerate(row):
            if len(tags) != 1 or not idx or not label:
                excluded["tag_count_or_row"] += len(tags)
                continue
            tag = tags[0]
            if tag.get("unitRef") not in usd or tag.get("scale") != SCALE:
                excluded["unit_or_scale"] += 1
                continue
            date = dates.get(tag.get("contextRef"))
            path = [t for a, b, t in head if a <= start and b >= end]
            if not date or [y for t in path for y in YEAR.findall(t)] != [date[:4]]:
                excluded["period"] += 1
                continue
            value = displayed(texts, idx)
            if value is None or abs(value) != money(visible(tag)):
                excluded["amount"] += 1
                continue
            facts.append({
                "row": row_number, "slot": sum(bool(v) for v in texts[:idx]), "label": label, "section": section, "path": path,
                "date": date, "signed": str(value), "workbook": (label, date, value) in workbook,
            })
    names = {(f["row"], f["label"]) for f in facts}
    repetitions = Counter(label for _, label in names)
    for f in facts:
        if repetitions[f["label"]] <= 1:
            f["section"] = ""
    repeated = Counter((f["row"], f["date"][:4]) for f in facts)
    unique = [f for f in facts if repeated[f["row"], f["date"][:4]] == 1]
    excluded["duplicate_period"] += len(facts) - len(unique)
    if len(unique) < 3 or len({f["date"][:4] for f in unique}) < 2:
        excluded["insufficient_periods_or_values"] += len(unique)
        return []
    return unique


def prepare(source, out, issuers):
    work = out / "input"
    work.mkdir(parents=True)
    truth, omitted = {}, Counter()
    for ticker in issuers:
        html = source / (ticker + ".html")
        xlsx = source / (ticker + ".xlsx")
        for file, digest in zip([html, xlsx], INPUTS[ticker][1:], strict=True):
            if sha256(file.read_bytes()).hexdigest() != digest:
                raise ValueError(f"Bad digest for {file}")
        root = etree.parse(html, etree.XMLParser(resolve_entities=False, no_network=True))
        dates = {
            c.get("id"): c.findtext(".//{*}endDate") or c.findtext(".//{*}instant")
            for c in root.iter("{*}context")
        }
        units = {u.get("id") for u in root.iter("{*}unit") if visible(u) == "iso4217:usd"}
        workbook = worksheet_keys(xlsx)
        for i, table in enumerate(root.iter("{*}table")):
            if table.find(".//{*}table") is not None:
                continue
            rows = rows_of(table)
            if not rows:
                omitted["unsupported_tables"] += 1
                continue
            facts = reference(rows, dates, units, workbook, omitted)
            if facts:
                key = f"{ticker}{i:03d}"
                (work / (key + ".html")).write_bytes(etree.tostring(table, encoding="utf-8", with_tail=False))
                truth[key] = facts
    (out / "truth.json").write_text(json.dumps(truth, indent=2))
    print(json.dumps({"tables": len(truth), "amounts": sum(map(len, truth.values())), "excluded": omitted}))


def declared(element):
    """Plain physical grid plus paths supported by explicit HTML header markings."""
    headers = {}
    rows = {}
    for cell in element["cells"]:
        rows.setdefault(cell["row"], []).append(cell)
        if cell.get("header") and norm(cell["text"]):
            for col in range(cell["col"], cell["col"] + cell.get("colspan", 1)):
                headers.setdefault(col, []).append(cell["text"])
    return {
        "columns": [{"col": col, "path": path} for col, path in headers.items()],
        "records": [{"row": i, "cells": cells} for i, cells in sorted(rows.items())],
    }


def index(table):
    headers = {c["col"]: list(map(norm, c.get("path", []))) for c in table["columns"]}
    anchors = {c["col"]: c.get("header_cells", []) for c in table["columns"]}
    by_row = {}
    for record in sorted(table["records"], key=lambda r: r["row"]):
        cells = sorted(record["cells"], key=lambda c: c["col"])
        nonempty = [cell for cell in cells if norm(cell["text"])]
        if not nonempty:
            continue
        texts = [norm(c["text"]) for c in nonempty]
        sections = record.get("section_rows", [])
        parent = by_row.get(sections[-1], {}).get("label", "") if sections else ""
        fields = {}
        for j, c in enumerate(nonempty):
            value = displayed(texts, j)
            if value is not None:
                fields[j] = (value, headers.get(c["col"], []))
        attempted = defaultdict(list)
        for figure in record.get("figures", []):
            attempted[figure["col"]].append(figure)
        by_row[record["row"]] = {
            "label": texts[0], "fields": fields, "section": parent,
            "declared_label": record.get("label_col") == nonempty[0]["col"], "role": record.get("role"),
            "attempted": attempted, "cells": nonempty, "anchors": anchors,
        }
    return list(by_row.values())


def cohorts(fact):
    if Decimal(fact["signed"]) < 0:
        yield "negative"
    if fact["section"]:
        yield "repeat"
    if fact["workbook"]:
        yield "workbook"
    if fact["label"].startswith(("total", "subtotal", "grandtotal")):
        yield "total"


def diagnostic(row, slot, value, strict):
    """Check figure recovery separately from unmodified text and header paths."""
    if not row or slot >= len(row["cells"]):
        return {}
    col = row["cells"][slot]["col"]
    attempted = row["attempted"].get(col)
    if not attempted:
        return {}
    counts = {"figures_attempted": 1}
    if len(attempted) != 1:
        return counts
    figure = attempted[0]
    parts = figure["parts"]
    cells = {c["col"]: c for c in row["cells"]}
    amount = Decimal(figure["decimal"])
    counts["figures_decimal"] = amount == value
    if (not strict or amount != value or col not in parts or parts != sorted(set(parts))
            or any(p not in cells for p in parts)):
        return counts
    for p in parts:
        for k in range(p, p + cells[p].get("colspan", 1)):
            anchors = row["anchors"].get(k)
            if not anchors or anchors[-1] != figure["header"]:
                return counts
    raw = "".join(norm(cells[p]["text"]) for p in parts)
    counts["figures_strict"] = money(raw) == value
    return counts


def compare(data, truth):
    rows = index(data[0]) if len(data) == 1 else []
    result = Counter(tables=1, single=len(data) == 1)
    for f in truth:
        expected = Decimal(f["signed"])
        row = rows[f["row"]] if f["row"] < len(rows) else None
        value, path = (row["fields"].get(f["slot"], (None, [])) if row else (None, []))
        label = bool(row and row["label"] == f["label"])
        placed = label and value == expected
        year = placed and [y for t in path for y in YEAR.findall(t)] == [f["date"][:4]]
        path_ok = year and path == f["path"]
        complete = path_ok and (not f["section"] or row["section"] == f["section"])
        result.update({
            "facts": 1, "placed_signed": placed, "with_year": year,
            "full_header": path_ok, "strict": complete,
        })
        result.update(diagnostic(row, f["slot"], expected, complete))
        if complete and row["declared_label"]:
            result["label_strict"] += 1
        for kind in cohorts(f):
            result[kind] += 1
            result[kind + "_strict"] += complete
            if kind == "total" and complete and row["role"] == "total":
                result["total_role"] += 1
    result["all_required"] += result["strict"] == result["facts"]
    return result


def checked(work, group):
    raw = (work / "truth.json").read_bytes()
    digest = sha256(raw)
    for p in sorted((work / "input").glob("*.html")):
        digest.update(p.name.encode() + b"\0" + sha256(p.read_bytes()).digest())
    if digest.hexdigest() != LOCK[group]:
        raise ValueError("Unexpected labels or fixture bytes. See pinned dependencies.")
    return json.loads(raw)


def score(work, group, binary, verbose):
    truth = checked(work, group)
    layouts = work / "raw"
    events = [json.loads(line) for line in (layouts / "librarian-parse.jsonl").read_text().splitlines()]
    if len(events) != len(truth) or {e["name"] for e in events} != set(truth):
        raise ValueError("Incomplete parse")
    totals = {"declared": Counter()}
    if binary:
        totals["records"] = Counter()
    for event in events:
        key = event["name"]
        status = event.get("result", {})
        if event["status"] != "parsed" or status.get("note") or status.get("already_parsed") or status["attempts"] != 1:
            raise ValueError("Parse failed, degraded, retried or reused")
        path = layouts / (key + ".layout.json")
        raw = path.read_bytes()
        layout = json.loads(raw)
        expected = blake3((work / "input" / (key + ".html")).read_bytes()).hexdigest()
        digest = blake3(raw).hexdigest()
        if layout["source_blake3"] != expected or status["layout_blake3"] != digest:
            raise ValueError("Input or layout digest mismatch")
        tables = [declared(t) for t in layout["document"]["elements"] if t.get("cells")]
        results = {"declared": compare(tables, truth[key])}
        if binary:
            proc = subprocess.run(
                [binary, "records", path, "--expect-layout", digest],
                check=True, capture_output=True, timeout=30,
            )
            view = json.loads(proc.stdout)
            if view["source_blake3"] != expected or view["layout_blake3"] != digest:
                raise ValueError("Records digest mismatch")
            results["records"] = compare(view["tables"], truth[key])
            for table in view["tables"]:
                checks = table.get("checks", [])
                results["records"].update({
                    "checks": len(checks),
                    "residuals": sum(any(int(n) for n in c["residuals"]) for c in checks),
                    "swap_hints": sum(bool(c.get("possible_swap")) for c in checks),
                    "unchecked_tables": int("total_unchecked" in table["review"]),
                })
        if verbose:
            print(key, json.dumps(results))
        for name, counts in results.items():
            totals[name].update(counts)
    print(json.dumps({"group": group, "input_key": LOCK[group], **totals}, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["sources", "prepare", "score"])
    parser.add_argument("group", choices=GROUPS.keys())
    parser.add_argument("--source", type=Path, default=Path("."))
    parser.add_argument("--work", type=Path, default=Path("."))
    parser.add_argument("--verbose", action="store_true", help="Print development table counts")
    parser.add_argument("--records", type=Path, help="Candidate binary for paired scoring")
    args = parser.parse_args()
    group = GROUPS[args.group]
    folder = args.work / args.group
    if args.action == "prepare":
        prepare(args.source, folder, group)
        checked(folder, args.group)
    elif args.action == "sources":
        for ticker in group:
            url = BASE + INPUTS[ticker][0]
            print(ticker + ".html", url)
            print(ticker + ".xlsx", url.rsplit("/", 1)[0] + "/Financial_Report.xlsx")
    else:
        if args.verbose and args.group != "dev":
            parser.error("Holdouts use aggregate checks")
        score(folder, args.group, args.records, args.verbose)


if __name__ == "__main__":
    main()
