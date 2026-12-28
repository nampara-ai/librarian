"""Paired native PDF checks for the record projection. Keep cases outside Git.

Generate on CPython 3.12, ReportLab 4.4.10, zlib 1.4. Each pair differs in
text object order. All sources are synthetic. Keep reserved layouts sealed
until the candidate and scoring methods are frozen. See review/records/PDF.md.
"""
import argparse
import json
import subprocess
from collections import Counter
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from reportlab.pdfbase.pdfmetrics import stringWidth
from reportlab.pdfgen.canvas import Canvas


def specimen(name):
    # Title, header rows (text, colspan), body rows and edge positions.
    if name == "postings":
        return ("Client trust ledger", [[("Transaction", 1), ("Debit", 1), ("Credit", 1)]], [
            ("Opening balance", "$1,833.50", ""),
            ("Court filing", "", "$300.00"),
            ("Process service", "", "$90.00"),
            ("Refund", "$90.00", ""),
            ("Additional retainer", "$900.00", ""),
            ("Expert invoice", "", "$900.00"),
            ("Wire fee", "", "$14.50"),
            ("Retainer transfer", "$75.00", ""),
            ("Total activity", "$2,898.50", "$1,304.50"),
        ], [42, 284, 421, 570], "vertical")
    if name == "divisions":
        return ("Operating statement in thousands of USD", [
            [("", 1), ("Sales", 2), ("Operating income", 2)],
            [("Division", 1), ("2025", 1), ("2024", 1), ("2025", 1), ("2024", 1)]], [
            ("Fabrication", "9,030", "8,900", "676", "650"),
            ("Repairs", "4,300", "4,035", "212", "(14)"),
            ("Leasing", "1,870", "1,870", "(101)", "80"),
            ("Industrial services", "4,050", "4,300", "745", "380"),
            ("Special projects", "1,000", "900", "(14)", "67"),
            ("Total", "20,250", "20,005", "1,518", "1,163"),
        ], [42, 198, 291, 384, 477, 570], "grid")
    if name == "office":
        return ("Office expenses (USD)", [[("Category", 1), ("Actual", 1), ("Budget", 1)]], [
            ("Downtown",),
            ("Rent", "$19,500", "$18,750"),
            ("Insurance", "$5,250", "$5,250"),
            ("Utilities", "$1,204", "$1,390"),
            ("Subtotal", "$25,954", "$25,390"),
            ("West branch",),
            ("Rent", "$12,000", "$12,500"),
            ("Insurance", "$4,710", "$5,250"),
            ("Utilities", "$1,390", "$1,204"),
            ("Subtotal", "$18,100", "$18,954"),
        ], [47, 272, 412, 565], "open")
    if name == "allowance":
        return ("Credit loss reserves (CAD millions)", [
            [("", 1), ("December 2025", 2), ("December 2024", 2)],
            [("Portfolio", 1), ("Gross", 1), ("Reserve", 1), ("Gross", 1), ("Reserve", 1)]], [
            ("Construction", "1,392", "(15)", "1,242", "(18)"),
            ("Commercial", "7,125", "(62)", "6,214", "(62)"),
            ("Credit cards", "174", "(7)", "192", "(9)"),
            ("Residential", "8,335", "(28)", "8,202", "(27)"),
            ("Automotive", "415", "(4)", "527", "(15)"),
            ("Agriculture", "232", "(3)", "257", "(4)"),
            ("Other", "183", "(2)", "114", "(3)"),
            ("Total", "17,856", "(121)", "16,748", "(138)"),
        ], [52, 200, 292, 378, 474, 560], "bands")
    if name == "stock":
        return ("Inventory movement in units", [
            [("Description", 1), ("Received", 1), ("Sold", 1), ("Returned", 1)]], [
            ("Clothing",),
            ("Youth", "128", "35", ""),
            ("Adult", "412", "119", "12"),
            ("Total clothing", "540", "154", "12"),
            ("Footwear",),
            ("Youth", "", "12", "4"),
            ("Adult", "35", "71", "2"),
            ("Total footwear", "35", "83", "6"),
            ("Grand total", "575", "237", "18"),
        ], [36, 210, 335, 463, 576], "grid")
    if name == "claims":
        return ("Claims by provider", [[("Provider", 1), ("Plan paid", 1), ("Share (%)", 1)]], [
            ("Jackson Medical", "$1,800.00", "90%"),
            ("Smith Clinic", "$125.00", "80%"),
            ("Liberty Pharmacy", "$48.35", "50%"),
            ("Grant Laboratories", "$84.53", "80%"),
            ("Westside Center", "$1,800.00", "85%"),
            ("Bridgeport Pharmacy", "$0.00", "0%"),
            ("Springfield Imaging", "$687.00", "95%"),
        ], [70, 285, 427, 542], "open")
    raise ValueError(name)


def draw(pdf, name, variant, vertical, source=None):
    title, headers, rows, edges, style = source or specimen(name)
    doc = Canvas(str(pdf), pagesize=(612, 792), invariant=1)
    x0, x1 = edges[0], edges[-1]
    top, step = 670, (21 if variant else 19)
    regular, bold = ("Times-Roman", "Times-Bold") if variant else ("Helvetica", "Helvetica-Bold")
    doc.setFont(bold, 15)
    doc.drawString(x0, top + 30, title)
    doc.setLineWidth(0.5)
    labels = []
    paths = [[] for _ in edges[:-1]]
    expected = []
    section = None
    h = len(headers)
    for i, content in enumerate(headers + rows):
        y = top - i * step
        group = i >= h and len(content) == 1
        total = i >= h and content[0].lower().startswith(("total", "subtotal", "grand total"))
        if group:
            section = content[0]
        if style == "grid" or i in (0, h) or group or total:
            doc.line(x0, y, x1, y)
        elif style == "bands" and i < h:
            doc.line(edges[1], y, x1, y)
        if i >= h and not group:
            expected.append({"values": content, "total": total, "section": section, "top": 792-y})
        if total:
            section = None
        cells = content if i < h else [(t, len(edges)-1 if group else 1) for t in content]
        j = 0
        for text, span in cells:
            left, right = edges[j], edges[j+span]
            if i < h and text:
                for column in paths[j:j+span]:
                    column.append(text)
            if style in ("grid", "vertical"):
                doc.line(left, y, left, y-step)
            if text:
                font = bold if i < h or group or total else regular
                width = stringWidth(text, font, 10)
                if width >= right - left - 12:
                    raise ValueError("Source text exceeds column")
                x = left + 6 if j == 0 else (left+right-width)/2 if i < h else right-6-width
                labels.append((x, y-step+6, text, font))
            j += span
        if j != len(edges)-1:
            raise ValueError("Source column count")
        if style in ("grid", "vertical"):
            doc.line(x1, y, x1, y-step)
    bottom = top - (h+len(rows))*step
    doc.line(x0, bottom, x1, bottom)
    if vertical:
        labels.sort(key=lambda item: (item[0], -item[1]))
    for x, y, text, font in labels:
        doc.setFont(font, 10)
        doc.drawString(x, y, text)
    doc.setFont(regular, 9)
    doc.drawString(x0, bottom-24, "Note: Figures reflect adjustments posted through the reporting date.")
    doc.showPage()
    doc.save()
    return {"paths": paths, "body": expected, "x": edges, "step": step}


def make(root, split):
    root.mkdir(parents=True)
    folder = root / "pdfs"
    folder.mkdir()
    names = ("postings", "divisions", "office") if split == "dev" else ("allowance", "stock", "claims")
    pages = {}
    for family in names:
        for font in range(2):
            for order in range(2):
                key = f"{family}-{font}-{order}"
                pdf = folder / (key + ".pdf")
                pages[key] = draw(pdf, family, font, order)
                pages[key]["sha256"] = sha256(pdf.read_bytes()).hexdigest()
    (root / "key.json").write_text(json.dumps(pages, sort_keys=True, indent=2))


LOCK = {
    "dev": "48ed04cd2292c79b6027bb44284b60e6d4cc62b4b2efd67c10969da685302cd4",
    "reserved": "3f60979f985d0209071bbf4922251aad57532ec2c4fa09ffffbf05f5a2919b40",
}


def checked(root, split):
    raw = (root / "key.json").read_bytes()
    if sha256(raw).hexdigest() != LOCK[split]:
        raise ValueError("Changed inputs. Check Python, zlib and ReportLab versions.")
    keys = json.loads(raw)
    for name, page in keys.items():
        data = (root / "pdfs" / (name + ".pdf")).read_bytes()
        if sha256(data).hexdigest() != page["sha256"]:
            raise ValueError("Changed PDF")
        page["source"] = blake3(data).hexdigest()
    return keys


def same_cell(cell):
    return (cell["row"], cell["col"], cell.get("rowspan", 1), cell.get("colspan", 1),
            cell["text"], cell["bbox"], cell.get("words", []))


def projected(raw, report):
    if report is None:
        return None
    tables = {t["element"]: t for t in report["tables"]}
    if len(tables) != len(report["tables"]) or set(tables) != {t["id"] for t in raw}:
        raise ValueError("Table identity changed")
    for source in raw:
        table = tables[source["id"]]
        cells = [c for r in table["records"] for c in r["cells"]]
        for x in ("page", "rows", "cols"):
            if table[x] != source[x]:
                raise ValueError("Table structure changed")
        if any(r["row"] != c["row"] for r in table["records"] for c in r["cells"]):
            raise ValueError("Record identity changed")
        if sorted(map(same_cell, cells)) != sorted(map(same_cell, source["cells"])):
            raise ValueError("Lost or altered cells")
    return tables[raw[0]["id"]] if len(raw) == 1 else None


def inspect(layout, key, report):
    # Each document has one table. Misses, splits and extra tables lose all credit.
    raw = [e for e in layout["document"]["elements"] if e.get("cells")]
    counts = Counter(pages=1, single_table=int(len(raw) == 1))
    out = projected(raw, report)
    cells = raw[0]["cells"] if len(raw) == 1 else []
    pos = {(c["row"], c["col"]): c for c in cells}
    if len(pos) != len(cells):
        raise ValueError("Repeated anchor")
    routes = {r["row"]: r for r in out["records"]} if out else {}
    paths = {c["col"]: c["path"] for c in out["columns"]} if out else {}
    heads = {c["col"]: c["header_cells"] for c in out["columns"]} if out else {}
    words = layout["pages"][0]["words"]
    if report is not None:
        counts["figures_emitted"] += sum(len(r["figures"]) for t in report["tables"] for r in t["records"])

    def header(j):
        return [cell["text"] for _, cell in sorted(pos.items())
                if cell.get("header") and cell["text"]
                and cell["col"] <= j < cell["col"] + cell.get("colspan", 1)]

    def proven(row, j, cell):
        # Require exact punctuation and all words centred in the printed slot.
        if not cell or not cell.get("words") or cell["text"] != row["values"][j]:
            return False
        if cell.get("rowspan", 1) != 1 or cell.get("colspan", 1) != 1:
            return False
        for w in cell["words"]:
            if not 0 <= w < len(words):
                raise ValueError("Invalid word ID")
            box = words[w]["bbox"]
            if not key["x"][j] <= box["x"] + box["w"]/2 < key["x"][j + 1]:
                return False
            if not row["top"] <= box["y"] + box["h"]/2 < row["top"] + key["step"]:
                return False
        return True

    exact = True
    for row in key["body"]:
        labels = [r for (r, j), c in pos.items() if j == 0 and proven(row, j, c)]
        r = labels[0] if len(labels) == 1 else None
        counts["rows"] += 1
        counts["labels"] += int(r is not None)
        role = routes.get(r, {}).get("role")
        expected_role = "total" if row["total"] else "data"
        sections = [pos.get((i, 0), {}).get("text") for i in routes.get(r, {}).get("section_rows", [])]
        section = [row["section"]] if row["section"] else []
        semantic = role == expected_role and sections == section and routes.get(r, {}).get("label_col") == 0
        if report is not None:
            counts["totals"] += int(row["total"])
            counts["correct_totals"] += int(row["total"] and role == "total")
            counts["spurious_totals"] += int(not row["total"] and role == "total")
            counts["correct_class_and_section"] += int(semantic)
        for j, text in enumerate(row["values"][1:], start=1):
            c = pos.get((r, j))
            if not text:
                counts["blanks"] += 1
                present = bool(c and c["text"] == "" and not c.get("words"))
                counts["explicit_blanks"] += int(present)
                exact &= present
                continue
            counts["amounts"] += 1
            bound = proven(row, j, c)
            counts["amount_at_label_and_position"] += int(bound)
            columns = paths.get(j, []) if report is not None else header(j)
            path = bound and columns == key["paths"][j]
            counts["amount_with_header_path"] += int(path)
            exact &= path
            if report is not None:
                counts["with_role_and_section"] += int(path and semantic)
                if not text.endswith("%"):
                    counts["decimal_positions"] += 1
                    decimal = Decimal(text.strip("()").replace("$", "").replace(",", ""))
                    if text.startswith("("):
                        decimal = -decimal
                    figs = [v for v in routes.get(r, {}).get("figures", []) if v["col"] == j]
                    counts["exact_source_decimals"] += int(
                        path and semantic and len(figs) == 1 and figs[0]["decimal"] == f"{decimal:.2f}"
                        and figs[0]["symbol"] == ("$" if "$" in text else None)
                        and figs[0]["parts"] == [j] and [figs[0]["header"]] == heads[j][-1:]
                    )
    counts["all_amounts_and_blanks"] += int(exact)
    return counts


def evaluate(args, keys):
    manifest = (args.layouts / "librarian-parse.jsonl").read_text().splitlines()
    events = [json.loads(value) for value in manifest]
    if len(events) != len(keys) or {e["name"] for e in events} != set(keys):
        raise ValueError("Incomplete parse")
    result = Counter()
    families = {}
    for event in events:
        key = keys[event["name"]]
        if event["status"] != "parsed":
            raise ValueError("Parse failure")
        status = event["result"]
        if status.get("note") or status.get("kept") or status["attempts"] != 1:
            raise ValueError("Degraded, reused or retried parse")
        path = args.layouts / (event["name"] + ".layout.json")
        payload = path.read_bytes()
        digest = blake3(payload).hexdigest()
        layout = json.loads(payload)
        if layout["source_blake3"] != key["source"] or digest != status["layout_blake3"]:
            raise ValueError("Layout mismatch")
        report = None
        if args.records:
            run = subprocess.run([args.records, "records", path, "--expect-layout", digest], check=True, capture_output=True, timeout=30)
            report = json.loads(run.stdout)
            if report["source_blake3"] != key["source"] or report["layout_blake3"] != digest:
                raise ValueError("Projection mismatch")
        values = inspect(layout, key, report)
        result.update(values)
        if args.split == "dev":
            families.setdefault(event["name"].split("-")[0], Counter()).update(values)
    return {"split": args.split, "input_key": LOCK[args.split], "counts": result, **families}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("split", choices=LOCK)
    cli.add_argument("root", type=Path)
    cli.add_argument("--layouts", type=Path, help="Existing parse output with --words. Omit to generate.")
    cli.add_argument("--records", type=Path, help="Librarian executable with the records command.")
    args = cli.parse_args()
    if args.records and not args.layouts:
        cli.error("--records requires --layouts")
    if not args.layouts:
        make(args.root, args.split)
    keys = checked(args.root, args.split)
    if args.layouts:
        print(json.dumps(evaluate(args, keys), indent=2, sort_keys=True))
