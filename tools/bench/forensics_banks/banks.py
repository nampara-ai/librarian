"""Independent FY2025 bank table check. Supply private source directory and optional projection.

Armenian Bank Financials, compiled by Haik Asatryan, CC BY 4.0.
https://github.com/HaikAsatryan/armenian-bank-financials
See PROTOCOL.md for the frozen scope, published units and attribution.
"""

import argparse
import csv
import hashlib
import json
import re
import subprocess
from collections import Counter, defaultdict
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

REVISION = "a51db3cbafbaeb60ebbe5e813336a2156d0ad40e"
PDF = "armenian-banks-2025.pdf"
SOURCE = "a0ac3b3b9f62b91de85a6ab796550bcb74e920adb827def0763e2bbf51478ba4"
FILES = {
    PDF: "9832a24719700cb61bb4083c0f217dda80757909a756d95e5737422e17e26c12",
    "raw.csv": "f9361a6a63ffad91a5c55f1b17c947cf5101b4ebcccfdca3d877c9b752fb19ff",
    "sources.csv": "0cc42da2a7492c24d3c783f61cf94bc69b44b5f3f7026a105f3bc4ca8b2390c1",
}
NAMES = {
    "ACBA Bank": "ACBA",
    "AMIO Bank": "AMIO",
    "ArmSwissBank": "ArmSwiss",
    "Byblos Bank Armenia": "Byblos",
    "Converse Bank": "Converse",
    "Mellat Bank": "Mellat",
    "VTB Bank (Armenia)": "VTB Armenia",
}
HEADERS = (
    "Assets, AMD bn",
    "Net profit, AMD bn",
    "ROE",
    "ROA",
    "Cost/income",
    "Cost of risk",
    "NIM",
    "Loans/deposits",
    "Asset growth",
)
CARD = (
    ("Assets", "Profit", "Deposits"),
    ("ROE", "ROA", "NIM"),
    ("Cost/income", "Loans/dep", "Growth"),
)
PLACES = (0, 1, 1, 1, 1, 2, 1, 0, 1, 0)
NUMBER = re.compile(r"[+-]?[0-9]{1,38}(?:\.[0-9]{1,18})?")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load(folder):
    for name, sha in FILES.items():
        require(digest(folder / name) == sha, f"Source mismatch for {name}")
    inventory = set()
    with (folder / "sources.csv").open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            key = row["bank"], row["year"]
            require(key not in inventory and row["unit"] == "AMD thousands", "Invalid unit or key")
            inventory.add(key)
    data = defaultdict(dict)
    with (folder / "raw.csv").open(encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            line = data[row["bank"], row["year"]]
            require(row["label"] not in line, "Duplicate raw label")
            line[row["label"]] = Fraction(row["value"])
    require(len(inventory) == 84 and inventory == data.keys(), "Incomplete inventory")
    for v in data.values():
        require(v["total_assets"] == v["total_liabilities"] + v["total_equity"], "Assets")
        require(v["net_profit"] == v["profit_before_tax"] - v["income_tax_expense"], "Profit")
        require(
            v["net_interest_income"] == v["interest_income"] - v["interest_expense"], "Interest"
        )
    return data


def measures(v, prior):
    def average(name):
        return (v[name] + prior[name]) / 2

    fees = v.get("net_fee_commission_income")
    if fees is None:
        fees = v["fee_commission_income"] - v["fee_commission_expense"]
    income = v["net_interest_income"] + fees + v["net_trading_fx_income"]
    expense = (
        v["staff_costs"] + v["other_operating_expenses"] + v.get("depreciation_amortization", 0)
    )
    return (
        v["total_assets"] / 1_000_000,
        v["net_profit"] / 1_000_000,
        100 * v["net_profit"] / average("total_equity"),
        100 * v["net_profit"] / average("total_assets"),
        100 * expense / income,
        100 * v["impairment_charge"] / average("loans_to_customers_net"),
        100 * v["net_interest_income"] / average("total_assets"),
        100 * v["loans_to_customers_net"] / v["due_to_customers"],
        100 * (v["total_assets"] / prior["total_assets"] - 1),
        v["due_to_customers"] / 1_000_000,
    )


def printed(v, index):
    precision = PLACES[index]
    # Require strict nearest-grid agreement. An exact tie stops the test.
    step = 10**precision
    scaled = v * step
    require(scaled.denominator != 2, "Rounding tie")
    q = Decimal(round(scaled)).scaleb(-precision)
    return f"{q:,.{precision}f}" + ("%" if 2 <= index <= 8 else "")


def ground_truth(folder):
    data = load(folder)
    banks = sorted(
        (b for b, year in data if year == "2025"),
        key=lambda b: -data[b, "2025"]["total_assets"],
    )
    derived = {}
    for bank in banks:
        name = NAMES.get(bank, bank)
        raw = measures(data[bank, "2025"], data[bank, "2024"])
        derived[name] = [printed(x, i) for i, x in enumerate(raw)]
    require(len(derived) == 17, "Bank count")
    command = ["pdftotext", "-layout", "-f", "8", "-l", "10", str((folder / PDF).resolve()), "-"]
    rendered = subprocess.check_output(command, timeout=30)
    pages = [
        [s.strip() for s in p.splitlines() if s.strip()] for p in rendered.decode().split("\f")
    ]
    page = pages[0]
    require(re.split(r"\s{2,}", page[2]) == ["Bank", *HEADERS], "Table headings")
    targets = {}
    for name, line in zip(derived, page[3:20], strict=True):
        tokens = line.split()
        require(" ".join(tokens[:-9]) == name, "Table bank order")
        require(tokens[-9:] == derived[name][:9], "Published table disagrees with calculations")
        for h, raw in zip(HEADERS, tokens[-9:], strict=True):
            form = "percent" if raw.endswith("%") else "amount"
            targets[name, h] = (form, Decimal(raw.removesuffix("%").replace(",", "")))
    # Separate profile grid. Confirm the same bank and all nine printed
    # fields per card, including deposits. Profiles earn no extraction credit.
    seen = []
    for page in pages[1:3]:
        for offset in (3, 11, 19):
            names = re.split(r"\s{2,}", page[offset])
            seen.extend(names)
            for i, fields in enumerate(CARD):
                row = offset + 1 + i * 2
                require(page[row].split() == list(fields) * len(names), "Profile fields")
                indices = ((0, 1, 9), (2, 3, 6), (4, 7, 8))[i]
                expected = [derived[n][j] for n in names for j in indices]
                require(page[row + 1].split() == expected, "Profile values")
    require(seen == list(derived), "Incomplete profiles")
    require(len(targets) == 153, "Table count")
    return targets, hashlib.sha256(rendered).hexdigest()


def norm(text):
    return " ".join((text or "").casefold().split())


def overlap(truth, predictions, select):
    expected = Counter(select(k, v) for k, v in truth.items())
    observed = Counter(select(k, v) for k, v in predictions if v is not None)
    return (expected & observed).total()


def score(targets, projection):
    require(projection["source_blake3"] == SOURCE, "Wrong source digest")
    require(re.fullmatch(r"[0-9a-f]{64}", projection["layout_blake3"]), "Invalid layout digest")
    truth = {(norm(n), (norm(h),)): value for (n, h), value in targets.items()}
    require(len(truth) == len(targets), "Collapsed key")
    claims = defaultdict(list)
    predicted = []
    ids = Counter()
    totals = Counter(page_tables=0, offered=0, outside=0, malformed=0)
    for table in projection["tables"]:
        if table["page"] != 8:
            continue
        totals["page_tables"] += 1
        paths = [tuple(norm(p) for p in path or []) for path in table["columns"]]
        for row in table["rows"]:
            stub = norm(row["label"])
            values = row["values"]
            require(len(values) == len(paths), "Ragged row")
            formats = row.get("formats") or [None] * len(paths)
            ids_by_value = row.get("word_ids") or [[] for _ in paths]
            for path, raw, unit, words in zip(paths, values, formats, ids_by_value, strict=True):
                if raw is None:
                    continue
                totals["offered"] += 1
                key = stub, path
                if isinstance(raw, str) and NUMBER.fullmatch(raw):
                    value = unit, Decimal(raw)
                else:
                    value = None
                    totals["malformed"] += 1
                words = words or []
                require(isinstance(words, list), "Invalid source links")
                require(all(type(i) is int and i >= 0 for i in words), "Invalid word index")
                ids.update(words)
                claims[key].append((value, words))
                predicted.append((key, value))
                if key not in truth:
                    totals["outside"] += 1

    outcomes = Counter(
        exact=0,
        wrong=0,
        multiple=0,
        unassigned=0,
        opposite_sign=0,
        format_mismatch=0,
        exact_with_distinct_word_ids=0,
        exact_with_printed_scale=0,
    )
    by_kind = defaultdict(Counter)
    for key, expected in truth.items():
        found = claims.get(key, [])
        if not found:
            state = "unassigned"
        elif len(found) > 1:
            state = "multiple"
        else:
            actual, words = found[0]
            if actual == expected:
                state = "exact"
                outcomes["exact_with_distinct_word_ids"] += int(
                    bool(words) and all(ids[i] == 1 for i in words)
                )
                outcomes["exact_with_printed_scale"] += int(
                    actual[1].as_tuple().exponent == expected[1].as_tuple().exponent
                )
            else:
                state = "wrong"
                if actual is not None:
                    outcomes["format_mismatch"] += int(actual[0] != expected[0])
                    outcomes["opposite_sign"] += int(expected[1] != 0 and actual[1] == -expected[1])
        outcomes[state] += 1
        by_kind[expected[0]][state] += 1
        by_kind[expected[0]]["targets"] += 1
    require(
        sum(outcomes[k] for k in ("exact", "wrong", "multiple", "unassigned")) == len(truth),
        "Key accounting error",
    )
    return {
        "layout_blake3": projection["layout_blake3"],
        "targets": len(truth),
        "strict": outcomes,
        "by_format": by_kind,
        "coverage": totals,
        "diagnostic_multisets": {
            "signed_value_and_format": overlap(truth, predicted, lambda k, v: v),
            "row_value_and_format": overlap(truth, predicted, lambda k, v: (k[0], v)),
            "path_value_and_format": overlap(truth, predicted, lambda k, v: (k[1], v)),
        },
    }


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder", type=Path)
    cli.add_argument("projection", type=Path, nargs="?")
    args = cli.parse_args()
    targets, poppler = ground_truth(args.folder)
    report = {
        "schema": "librarian-rd-armenian-bank-table-v1",
        "credit": "Armenian Bank Financials, compiled by Haik Asatryan, CC BY 4.0.",
        "source": "https://github.com/HaikAsatryan/armenian-bank-financials/tree/" + REVISION,
        "license": "https://creativecommons.org/licenses/by/4.0/",
        "source_sha256": FILES,
        "script_sha256": digest(Path(__file__)),
        "poppler_layout_sha256": poppler,
        "input_checks": {
            "banks": len({k[0] for k in targets}),
            "accounting_checks": 84 * 3,
            "verified_page_8_fields": len(targets),
            "verified_repeated_profile_values": 136,
            "verified_profile_deposits": 17,
        },
    }
    if args.projection is not None:
        raw = args.projection.read_bytes()
        report["projection_sha256"] = hashlib.sha256(raw).hexdigest()
        report["evaluation"] = score(targets, json.loads(raw))
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
