"""Counterexamples and positive controls for records on actual HTML layouts.

Run with Python 3.12 and blake3. Keep the private parse folders outside Git.
The named groups use distinct tables. All examples are synthetic. Numeric
proposals on identifier strings or years are informational, excluded from
the signed figure score. See --help for the reproducible two-step invocation.
"""

import argparse
import json
import subprocess
from collections import Counter
from decimal import Decimal
from hashlib import sha256
from html import escape
from pathlib import Path

from blake3 import blake3

# H = explicit header, h = implicit header, D = quantity, T = total, S = active
# section, I = identifier or year data, X = unsupported precision or notation,
# U = a real item missing all its readings. Integer prefix with * sets colspan.
# Gold roles and values live in this source, outside the parse inputs.
DEV = [
    "ICadet|2018|2019;IGuide|2017|2021;IClerk|2013|2017",
    "HTrip|First year|Last year;ICadet|2018|2019;IGuide|2017|2021;IClerk|2013|2017",
    "HProduct|2018|2019;DGeneric|29|17;DCash|11|13;DTotal Care|12|30",
    "HPlant|Vehicle ID|Permit ID;IEast|003734|00012;IWest|010502|00230;INorth|412137|53434",
    "HProgram|2025|2024;SCommercial||;DRent|2012|120;DMisc|431|521;SPrivate||;"
    "DRent|400|230;DMisc|72|65",
    "HRegion|2025|2024;SWest:||;DCalls|33|91;DInvoices|36|99;SEast:||;DCalls|11|39;DInvoices|16|20",
    "HDivision|Sales|Costs;DNorth|2020|2100;DSouth|1150|900;TTotal|3170|3000",
    "H|2*Quarter ending;H|June 30|June 30;HAccount|2025|2024;DTech|30|40;"
    "DNetwork|20|30;TTotal|50|70",
    "h|2*Quarter ending;h|June 30|June 30;h|2025|2024;DTech|30|40;DNetwork|20|30;TTotal|50|70",
    "h|2025|2024;DRepairs|$44|($10);DTravel|27|18;TTotal|71|8",
    "HName|Paid|Pending;XEagle|1,32|0.0;XOur client|1.4%|1,5;XRiver|(90|−(23)",
    "HCounty|Receipts|Penalties;DEast|31|82;ULakeside||;DWest|42|11;DNorth|22|15",
]

RESERVED = [
    "H|3*Taxable proceeds;hProperty|2020|2019|2018;DPier|235|112|90;"
    "DDock|305|30|100;TSubtotal|540|142|190",
    "h|2*Six months ended|2*Year ended;h|2*December 31|2*December 31;"
    "h|2023|2022|2023|2022;DClaims|105|41|215|88;DRecovery|(25)|(2)|(47)|(8);TTotal|80|39|168|80",
    "h|2*2021|2*2020;h|Units|Costs|Units|Costs;DMasks|100|135.50|50|77.00;"
    "DGloves|25|50.00|30|65.00",
    "HAccount|2*2023|2*2022;DPayroll|2*1935|2*1911;DFactory|2*1850|2*1878;DInvestment|2*32|2*359",
    "H|2*Head count;HOffice|Actual|Projected;DTampa|2120|2030;"
    "DColumbus|2024|2015;DOrlando|3114|4120",
    "hCountry|2026|2025;DGreece|€229|€373;DItaly|€301|€299;TGrand Total|€530|€672",
    "hFactory|Quantity|Cost;DCentral|11|2003;DNorthwest|25|2015;DSouthwest|9|49",
    "HRegion|Fuel|Tools;S3*Marine;DNorth|20|19;DEast|42|33;S3*Land;DNorth|85|103;DEast|30|39",
    "h|2022|2021;SPensions||;DRetired|79|48;DOther|30|42;SDisability||;DRetired|19|5;DOther|14|36",
    "HLocation|Planned|Observed;SValley||;DPrimary|42|15;DOverflow|13|17;"
    "SReserve||;DPrimary|73|58;DOverflow|15|31",
    "HSource|2023|2022;DBuilding|300|400;UClosed property||;DEquipment|221|284;DStorage|102|96",
    "HSite|Monday|Tuesday|Wednesday;DLab|31|39|41;UOutpost|||;DOffice|50|33|48;DAnnex|41|29|51",
    "h|2020|2019;DAir|11|29;DGround|8|9;DTotal Logistics|20|20",
    "HPlan|2022|2021;DGeneral|14|29;DPremium|41|32;DGrand Totality|42|5",
    "ICivic hall|1900|1941;IStation|1942|1986;IMuseum|1977|2003;IRailway|1873|1922",
    "IAtlanta|1980|1990|2000;IDenver|1985|1995|2005;IAustin|1982|1992|2002",
    "HFacility|Opened|Closed;IPool|2012|2017;ITrail|1990|2023;ITerrace|1987|2021",
    "HName|Badge ID|Postal code;ICam|000088|02131;IAli|001124|10118;IEd|020013|00142",
    "HName|Phone|Parcel;IJay|8000000111|0032;IAnn|8000000137|0025;IMay|8000000124|0018",
    "HInvoice|2026|2025;XSimple|25.0|4.999;XComplex|–|··;XDiscount|8%|5.01%",
    "HBroker|Fund A|Fund B;XListed|−(9.20)|$£77;XUnlisted|(90.01|8,10;XLocal|10,50|42,25",
    "HProgram|2026|2025;DGrants|$1,123.00|$995;DInterest|−33|($12.50);TTotal|$1,090.00|$982.50",
    "HBranch|New|Closed|Moved;DRed|120|2|13;DBlue|77|31|48;DGreen|62|4|6;TTotal|259|37|67",
    "HExpense|2024|2024;DCorporate|2019|2024;DRetail|42|18;TTotal|2061|2042",
]


def build(spec):
    cells, rows, body = {}, [], []
    for i, line in enumerate(spec.split(";")):
        kind = line[0]
        tag = "th" if kind == "H" else "td"
        rows.append(kind)
        body.append("<tr>")
        j = 0
        for raw in line[1:].split("|"):
            n, sep, value = raw.partition("*")
            span, text = (int(n), value) if sep else (1, n)
            cells[i, j] = text, span
            body.append(f'<{tag} colspan="{span}">{escape(text)}</{tag}>')
            j += span
        if i == 0:
            width = j
        elif j != width:
            raise ValueError("Nonrectangular source")
        body.append("</tr>")
    src = '<html><head><meta charset="utf-8"></head><body><table>'
    return (src + "".join(body) + "</table></body></html>").encode(), rows, cells


def samples(group):
    source = DEV if group == "dev" else RESERVED
    return {f"t{i:02d}": (line, *build(line)) for i, line in enumerate(source)}


def fingerprint(group):
    digest = sha256()
    for line, src, _, _ in samples(group).values():
        digest.update(line.encode() + b"\0" + src + b"\0")
    return digest.hexdigest()


LOCK = {
    "dev": "65c18e334991543bdf05d9a409df925582d17a14974ad6e414c4004ec1c14f3f",
    "reserved": "5ae4c4c0ca014648e0594cc8da3580f3e7005479bed578810e77c75d812e4571",
}


def score(table, kinds, cells):
    rows = table["records"]
    projected = [
        (row["row"], c["col"], c["text"], c.get("colspan", 1)) for row in rows for c in row["cells"]
    ]
    if projected != [(i, j, text, n) for (i, j), (text, n) in cells.items()]:
        raise ValueError("Source position, text or span changed")
    if [r["row"] for r in rows] != list(range(len(kinds))):
        raise ValueError("Row identities changed")

    depth = sum(kind in "Hh" for kind in kinds)
    if len(table["columns"]) != max(j + n for (_, j), (_, n) in cells.items()):
        raise ValueError("Wrong number of columns")
    headers = []
    for j, c in enumerate(table["columns"]):
        truth = [
            ([i, k], s) for (i, k), (s, n) in cells.items() if i < depth and k <= j < k + n and s
        ]
        headers.append(
            c["col"] == j and list(zip(c["header_cells"], c["path"], strict=True)) == truth
        )

    exact = table["header_rows"] == depth and all(headers)
    stats = Counter(
        tables=1,
        headers_exact=int(exact),
        sections=kinds.count("S"),
        totals=kinds.count("T"),
        checks=len(table["checks"]),
    )
    strict, section = set(), []
    for i, (kind, row) in enumerate(zip(kinds, rows, strict=True)):
        role = row["role"]
        if kind == "S":
            section = [i]
            stats["sections_found"] += role == "section"
        stats["false_section"] += role == "section" and kind != "S"
        stats["false_total"] += role == "total" and kind != "T"
        stats["body_as_header"] += i >= depth and role == "header"
        stats["header_as_body"] += i < depth and role != "header"
        figures = row["figures"]
        if kind == "I":
            stats["id_year_slots"] += len(row["cells"]) - 1
            stats["id_year_figures"] += len(figures)
            continue
        if kind == "X":
            stats["unsupported_slots"] += len(row["cells"]) - 1
        if kind not in "DT":
            stats["other_figures"] += len(figures)
            continue
        stats["section_rows"] += bool(section)
        stats["section_rows_matched"] += bool(section) and row["section_rows"] == section
        stats["wrong_section"] += bool(row["section_rows"]) and row["section_rows"] != section
        stats["emitted"] += len(figures)
        for cell in row["cells"][1:]:
            col = cell["col"]
            text = cell["text"].replace("−", "-").replace(",", "").strip("$€£()")
            expected = Decimal(text) * (-1 if "(" in cell["text"] else 1)
            symbol = next((s for s in "$€£" if s in cell["text"]), None)
            stats["required"] += 1
            actual = [f for f in figures if f["col"] == col]
            if not actual:
                stats["miss"] += 1
            elif len(actual) != 1 or Decimal(actual[0]["decimal"]) != expected:
                stats["wrong_decimal"] += 1
            else:
                stats["correct_decimal"] += 1
                (f,) = actual
                if (
                    headers[col]
                    and table["header_rows"] == depth
                    and row["section_rows"] == section
                    and row["label_col"] == 0
                    and role == ("total" if kind == "T" else "data")
                    and f["header"] == table["columns"][col]["header_cells"][-1]
                    and f["parts"] == [col]
                    and f["symbol"] == symbol
                ):
                    strict.add((i, col))
        if kind == "T":
            section = []
    for c in table["checks"]:
        stats["false_check"] += kinds[c["total_row"]] != "T"
        stats["alerts"] += any(int(s) for s in c["residuals"])
        stats["swap_hints"] += c["possible_swap"] is not None
    stats["strict"] = len(strict)
    return stats, strict


def evaluate(work, cases, binaries, verbose):
    logs = [
        json.loads(line) for line in (work / "raw/librarian-parse.jsonl").read_text().splitlines()
    ]
    if len(logs) != len(cases) or {e["name"] for e in logs} != set(cases):
        raise ValueError("Incomplete parse")
    counts = {label: Counter() for label in binaries}
    overlap = Counter()
    for event in logs:
        key = event["name"]
        status = event["result"]
        if (
            event["status"] != "parsed"
            or status.get("note")
            or status["attempts"] != 1
            or status.get("already_parsed")
        ):
            raise ValueError("Degraded parse")
        _, src, kinds, cells = cases[key]
        path = (work / "raw" / (key + ".layout.json")).resolve()
        digest = blake3(path.read_bytes()).hexdigest()
        if blake3(src).hexdigest() != status["source_blake3"] or digest != status["layout_blake3"]:
            raise ValueError("Untrusted layout")
        (original,) = [
            e for e in json.loads(path.read_bytes())["document"]["elements"] if e["role"] == "table"
        ]
        correct = {}
        for name, binary in binaries.items():
            proc = subprocess.run(  # noqa: S603 - caller supplies a trusted local executable
                [binary, "records", path, "--expect-layout", digest],
                capture_output=True,
                check=True,
                timeout=30,
            )
            report = json.loads(proc.stdout)
            if (
                report["layout_blake3"] != digest
                or report["source_blake3"] != status["source_blake3"]
            ):
                raise ValueError("Untrusted records")
            (table,) = report["tables"]
            outputs = [cell for row in table["records"] for cell in row["cells"]]
            if table["element"] != original["id"] or outputs != original["cells"]:
                raise ValueError("Changed input cell or element identity")
            stats, correct[name] = score(table, kinds, cells)
            counts[name].update(stats)
            if verbose:
                print(key, name, json.dumps(+stats))
        if len(binaries) == 2:
            overlap["gained"] += len(correct["after"] - correct["before"])
            overlap["lost"] += len(correct["before"] - correct["after"])
    return {"key": LOCK[work.name], **counts, "strict_changes": overlap}


def main():
    parser = argparse.ArgumentParser(
        description="Use <split> <folder> --parse APP --pdfium FILE to generate and parse, then "
        "<split> <folder> --before CLI --after CLI to compare the receipt-verified layouts."
    )
    parser.add_argument("split", choices=LOCK)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--parse", type=Path)
    parser.add_argument("--pdfium", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path)
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()
    if args.verbose and args.split != "dev":
        parser.error("Reserved counts are aggregate")
    if fingerprint(args.split) != LOCK[args.split]:
        raise ValueError("Unexpected source cases")
    work = args.folder.resolve() / args.split
    cases = samples(args.split)
    if args.parse:
        if not args.pdfium:
            parser.error("Supply PDFium with the parser")
        (work / "input").mkdir(parents=True)
        for name, (_, src, _, _) in cases.items():
            (work / "input" / (name + ".html")).write_bytes(src)
        subprocess.run(  # noqa: S603 - caller supplies a trusted local executable
            [
                args.parse.resolve(),
                "--library",
                work / "local",
                "parse",
                work / "input",
                "-o",
                work / "raw",
                "--pdfium",
                args.pdfium.resolve(),
                "--create-output",
                "--words",
                "--furniture",
                "--link-labels",
                "--jobs",
                "1",
                "--json",
            ],
            capture_output=True,
            check=True,
            timeout=180,
        )
    if args.before:
        bins = {"before": args.before.resolve()}
        if args.after:
            bins["after"] = args.after.resolve()
        print(json.dumps(evaluate(work, cases, bins, args.verbose), indent=2))
    elif args.after or not args.parse:
        parser.error("Supply --before to evaluate")


if __name__ == "__main__":
    main()
