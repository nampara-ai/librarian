"""Independent source mutations for arithmetic checks on native PDF records.

The two opposite changes in balanced_swap cancel. The document supplies no
cross-footing evidence of that mistake. A zero residual cannot prove accuracy.
"""
import argparse
import json
import subprocess
from pathlib import Path

from blake3 import blake3
from record_pdf import draw, projected
from record_pdf_peer import run_peer

CASES = ("clean", "unique", "ambiguous", "one_cent", "balanced_swap", "mixed_currency", "same_heading", "collision")


def amount(n):
    return ("(" if n < 0 else "") + f"{abs(n)//100:,}.{abs(n)%100:02}" + (")" if n < 0 else "")


def statement(name):
    if name == "collision":
        return ("Funds by client", [[("Account", 1), ("Cash", 1), ("Cash", 1), ("Cash (2)", 1)]],
                [("North", "13,210", "18,705", "10,385"), ("East", "16,800", "25,300", "14,000"),
                 ("Central", "5,620", "3,180", "5,700"), ("South", "10,210", "18,000", "21,650")],
                [51, 219, 334, 447, 561], "grid")
    headers = ["2025", "2024"]
    if name == "mixed_currency":
        headers = ["2025 USD", "2024 EUR"]
    elif name == "same_heading":
        headers = ["Cash", "Cash"]
    rows = [[125000, 120000], [9000, 3500], [-1000, 1000], [4000, 6000]]
    if name in ("ambiguous", "balanced_swap"):
        rows[1] = [3500, 8500]
    total = [sum(column) for column in zip(*rows, strict=True)]
    if name == "one_cent":
        total[1] += 1
    elif name != "clean":
        rows[0].reverse()
    if name == "balanced_swap":
        rows[1].reverse()
    terms = ("Retainers", "Services", "Other", "Miscellaneous", "Total")
    body = [(label, amount(a), amount(b))
            for label, (a, b) in zip(terms, [*rows, total], strict=True)]
    return ("Receipts", [[("Source", 1), (headers[0], 1), (headers[1], 1)]], body,
            [51, 286, 420, 561], "grid")


def score(root, layouts, records, peer):
    out = {}
    for name in CASES:
        path = layouts / (name + ".layout.json")
        data = path.read_bytes()
        layout = json.loads(data)
        digest = blake3(data).hexdigest()
        job = subprocess.run([records, "records", path, "--expect-layout", digest], check=True,
                             capture_output=True, timeout=30)
        report = json.loads(job.stdout)
        source = blake3((root / (name + ".pdf")).read_bytes()).hexdigest()
        if source != report["source_blake3"] or digest != report["layout_blake3"]:
            raise ValueError("Mismatched artifacts")
        projected([e for e in layout["document"]["elements"] if e.get("cells")], report)
        table, = report["tables"]
        rows = [[c["text"] for c in r["cells"]] for r in table["records"]]
        expected = statement(name)
        if rows != [[x for x, _ in expected[1][0]], *map(list, expected[2])]:
            raise ValueError(f"Different source grouping in {name}")
        out[name] = {"checks": table["checks"], "review": table["review"]}
        if name == "collision":
            amounts = {value for row in rows[1:] for value in row[1:]}
            out[name]["unique_amounts_preserved"] = len(amounts)
            out[name]["record_figures"] = sum(len(r["figures"]) for r in table["records"])
            if peer:
                tables, = run_peer(peer, [(root / (name + ".pdf")).resolve()])
                found = {value for t in tables for r in t.get("records", []) for value in r["cells"].values()}
                out[name]["peer_amounts_present"] = len(amounts & found)
    return out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--layouts", type=Path)
    parser.add_argument("--records", type=Path)
    parser.add_argument("--peer", type=Path)
    args = parser.parse_args()
    if bool(args.layouts) != bool(args.records):
        parser.error("Use both --records and --layouts to score")
    if args.layouts:
        print(json.dumps(score(args.root, args.layouts, args.records, args.peer), indent=2))
    else:
        args.root.mkdir(parents=True)
        for case in CASES:
            draw(args.root / (case + ".pdf"), case, 0, False, statement(case))
