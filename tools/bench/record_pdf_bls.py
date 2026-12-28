"""Independent PDF transfer check for the June 2025 employment cost release.

Supply the original eci_07312025.{pdf,htm} from https://www.bls.gov/news.release/archives/
as eci.pdf and eci.htm. The numbered statistical tables use pages 4 to 20.
Extract against the PDF alone. Keep reference HTML outside the parser workspace.
Only aggregate measurements leave the scorer. No LLM, fuzzy matching or tuning.
"""
import argparse
import json
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path
from unicodedata import normalize

from blake3 import blake3
from lxml import html
from record_pdf import projected

PDF = "6664ee9985c62e9f15f3cfa36e853f7d01bf6f9f0171f011ab5b1444578b8af6"
HTML = "1646026d48ad439cbdaa4b77b0fb2fa4465eac43a3ed94f8ed53d9c77e6526f5"
# Page starts transcribed from the numbered titles, plus an exclusive end.
PAGES = [4, 6, 8, 9, 10, 12, 13, 14, 15, 17, 18, 19, 20, 21]


def collapse(text):
    return "".join(normalize("NFKC", text).replace("−", "-").split())


def heading(text):
    # Typography differs between the PDF and HTML. Keep every digit, operator
    # and word in sequence, including any reference number. Ignore dot leaders.
    return collapse(text).casefold().rstrip(".")


def reference(document, number):
    table = document.get_element_by_id(f"ect_t{number}")
    names = {cell.get("id"): cell.text_content() for cell in table.xpath("./thead//th")}
    result = []
    for row in table.xpath("./tbody/tr[td[@headers]]"):
        labels = row.xpath("./th")
        values, paths = [], []
        for cell in row.xpath("./td[@headers]"):
            key, *ids = cell.get("headers").split()
            if len(labels) != 1 or key != labels[0].get("id") or not ids:
                raise ValueError("Ambiguous reference row")
            paths.append(heading("".join(names[i] for i in ids)))
            value, = cell.xpath('./span[@class="datavalue"]')
            values.append(collapse(value.text_content()))
        result.append((values, heading(labels[0].text_content()), paths))
    return result


def candidates(table, report):
    if report:
        columns = {x["col"]: x["path"] for x in report["columns"]}
        if len(columns) != len(report["columns"]):
            raise ValueError("Duplicate record column")
    else:
        columns = {j: [c["text"] for c in sorted(table["cells"], key=lambda e: e["row"])
                       if c.get("header") and c["col"] <= j < c["col"] + c.get("colspan", 1)]
                   for j in range(table["cols"])}
    paths = [heading("".join(columns[j])) for j in range(1, table["cols"])]
    matrix = {}
    for cell in table["cells"]:
        row = matrix.setdefault(cell["row"], {})
        if cell["col"] in row:
            raise ValueError("Duplicate cell anchor")
        if cell.get("rowspan", 1) == 1 and cell.get("colspan", 1) == 1:
            row[cell["col"]] = cell["text"]
    for _, row in sorted(matrix.items()):
        if set(row) == set(range(table["cols"])):
            yield ([collapse(row[j]) for j in range(1, len(row))], heading(row[0]), paths)


def ordered(expected, observed):
    # Longest common subsequence. Each complete vector is used at most once.
    best = [0] * (len(expected)+1)
    for actual in observed:
        prev = best
        best = [0]
        for i, wanted in enumerate(expected):
            best.append(max(best[i], prev[i+1], prev[i]+int(wanted == actual)))
    return best[-1]


def score(document, tables, projections):
    results = Counter()
    for number, (start, end) in enumerate(zip(PAGES[:-1], PAGES[1:], strict=True), start=1):
        gold = reference(document, number)
        observed = [row for t in tables if start <= t["page"] < end
                    for row in candidates(t, projections.get(t["id"]))]
        results["reference_rows"] += len(gold)
        results["reference_values"] += sum(len(v[0]) for v in gold)
        for k, label in ((1, "values"), (2, "values_and_stub"), (3, "values_stub_and_header_paths")):
            count = ordered([x[:k] for x in gold], [x[:k] for x in observed])
            results[label] += count
            results[label+"_all_rows"] += int(count == len(gold))
    if results["reference_rows"] != 426 or results["reference_values"] != 4055:
        raise ValueError("Reference count changed")
    return results


def run(args):
    pdf, page = (args.sources / "eci.pdf").read_bytes(), (args.sources / "eci.htm").read_bytes()
    if sha256(pdf).hexdigest() != PDF or sha256(page).hexdigest() != HTML:
        raise ValueError("Different BLS release or changed file")
    raw = args.layout.read_bytes()
    data = json.loads(raw)
    if data["source_blake3"] != blake3(pdf).hexdigest() or data["summary"]["pages"] != 20:
        raise ValueError("Different source or page count")
    tables = [e for e in data["document"]["elements"] if e.get("cells")]
    projections = {}
    if args.records:
        job = subprocess.run([args.records, "records", args.layout],
                             check=True, capture_output=True, timeout=30)
        report = json.loads(job.stdout)
        if report["layout_blake3"] != blake3(raw).hexdigest() or report["source_blake3"] != data["source_blake3"]:
            raise ValueError("Record digest mismatch")
        projected(tables, report)
        projections = {t["element"]: t for t in report["tables"]}
    return score(html.fromstring(page), tables, projections)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", type=Path)
    parser.add_argument("layout", type=Path)
    parser.add_argument("--records", type=Path)
    print(json.dumps(run(parser.parse_args()), sort_keys=True, indent=2))
