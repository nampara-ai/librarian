"""Prepare blinded one-page Native PDF and Treasury API answer pairs.

See PROTOCOL.md for coverage, unit assumptions, source checks and replay.
"""

import argparse
import hashlib
import json
import re
import subprocess
import unicodedata
from decimal import ROUND_HALF_UP, Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

MANIFEST = Path(__file__).with_name("treasury.json")
MONTHS = [f"{yr}{mo}" for yr in range(2021, 2026) for mo in ("06", "09")]
PAGES = {3: 9, 4: 10, 9: 38}
FLOWS = ("current_month_rcpt_outly_amt", "current_fytd_rcpt_outly_amt", "prior_fytd_rcpt_outly_amt")
FIELDS = {
    3: (*FLOWS, "current_year_budget_est_amt"),
    4: tuple(
        f"{t}_{q}_amt"
        for t in ("current_month", "current_fytd", "prior_fytd")
        for q in ("gross_rcpt", "refund", "net_rcpt")
    ),
    9: FLOWS,
}
PATHS = {
    3: [
        "This Month",
        "Current Fiscal Year to Date",
        "Comparable Prior Period Year to Date",
        "Budget Estimates Full Fiscal Year",
    ],
    4: [
        f"{period} {kind}"
        for period in ("This Month", "Current Fiscal Year to Date", "Prior Fiscal Year to Date")
        for kind in ("Gross Receipts", "Refunds (Deduct)", "Receipts")
    ],
    9: ["This Month", "Fiscal Year to Date", "Comparable Period Prior Fiscal Year"],
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fingerprint(ob):
    return sha(json.dumps(ob, sort_keys=True, separators=(",", ":")).encode())


def token(s):
    return re.sub("[^a-z0-9]", "", unicodedata.normalize("NFKC", s).casefold())


def amount(field, raw):
    if raw == "null":
        return None
    value = Decimal(raw)
    if field != "current_year_budget_est_amt":
        value /= 1_000_000
    rounded = value.to_integral_value(rounding=ROUND_HALF_UP)
    return int(rounded) if rounded else None


def source(archive, date, table=None):
    if table is None:
        url = (
            "https://fiscaldata.treasury.gov/static-data/published-reports/mts/"
            f"MonthlyTreasuryStatement_{date}.pdf"
        )
        dest = archive / f"{date}.pdf"
    else:
        url = (
            "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v1/accounting/"
            f"mts/mts_table_{table}?filter=record_date:eq:{date[:4]}-{date[4:]}-30"
            "&page%5Bsize%5D=5000"
        )
        dest = archive / f"{date}-{table}.json"
    if not dest.exists():
        dest.write_bytes(
            subprocess.check_output(
                [
                    "curl",
                    "-qfsSL",
                    "--max-time",
                    "60",
                    "--proto",
                    "=https",
                    "--max-filesize",
                    "7500000",
                    url,
                ]
            )
        )
    return dest


def answers(raw, date, table):
    doc = json.loads(raw)
    src = sorted(doc["data"], key=lambda d: int(d["print_order_nbr"]))
    if len(src) != doc["meta"]["total-count"]:
        raise ValueError("Partial API response")
    values = []
    for i, rec in enumerate(src, 1):
        if (
            rec["record_date"] != f"{date[:4]}-{date[4:]}-30"
            or int(rec["table_nbr"]) != table
            or int(rec["print_order_nbr"]) != i
            or set(k for k in rec if k.endswith("_amt")) != set(FIELDS[table])
        ):
            raise ValueError("Unexpected API schema")
        values.append([rec["classification_desc"], [rec[k] for k in FIELDS[table]]])
    return values


def visible(values, table):
    rows = []
    for name, raw in values:
        numbers = [amount(k, val) for k, val in zip(FIELDS[table], raw, strict=True)]
        if any(n is not None for n in numbers):
            rows.append([name, numbers])
    return rows


def check_text(text, table, rows):
    """Require the label suffix followed by the signed row vector in page order."""
    if f"Table {table}." not in text:
        raise ValueError("Missing schedule")
    # Wrapped rows can place the reference mark 1 before or after the first figure.
    tokens = re.findall(r"[a-z]+|[+-]?\d[0-9,]*", text.lower())
    cursor = 0
    for name, amounts in rows:
        expected = [n for n in amounts if n is not None]
        label = token(name)
        joined = ""
        for i in range(cursor, len(tokens)):
            term = tokens[i]
            if term.isalpha():
                joined += term
                continue
            if joined.endswith(label):
                candidates = []
                for t in tokens[i : i + len(expected) + 1]:
                    if t.isalpha():
                        break
                    candidates.append(int(t.rstrip(",").replace(",", "")))
                if candidates[: len(expected)] == expected:
                    cursor = i + len(expected)
                    break
                if any(
                    candidates[j] == 1 and candidates[:j] + candidates[j + 1 :] == expected
                    for j in range(min(2, len(candidates)))
                ):
                    cursor = i + len(expected) + 1
                    break
            joined = ""
        else:
            raise ValueError(f"Printed amount sequence not confirmed for {name}")


def prepare(work, manifest):
    pdf.TOOLS.mupdf_display_warnings(False)
    pdf.TOOLS.mupdf_display_errors(False)
    archive, pages = work / "archive", work / "pdfs"
    archive.mkdir(exist_ok=True, parents=True)
    pages.mkdir(exist_ok=True)
    data, pins = {}, {}
    for date in MONTHS:
        original = source(archive, date)
        pins[original.name] = sha(original.read_bytes())
        if pins[original.name] != manifest["sources"][original.name]:
            raise ValueError("Source PDF changed")
        text = subprocess.check_output(
            ["pdftotext", "-q", "-layout", original, "-"], text=True
        ).split("\f")
        with pdf.open(original) as doc:
            for table, page in PAGES.items():
                raw = source(archive, date, table)
                values = answers(raw.read_bytes(), date, table)
                pins[raw.name] = fingerprint(values)
                if pins[raw.name] != manifest["sources"][raw.name]:
                    raise ValueError("Publisher values changed")
                rows = visible(values, table)
                if date != "202309":
                    check_text(text[page - 1], table, rows)
                stem = f"p{len(data):03d}"
                target = pages / (stem + ".pdf")
                with pdf.open(original) as one:
                    one.select([page - 1])
                    one.save(target, garbage=1, no_new_id=True)
                with pdf.open(target) as single:
                    raster = sha(doc[page - 1].get_pixmap().samples)
                    if len(single) != 1 or raster != sha(single[0].get_pixmap().samples):
                        raise ValueError("Page slice changed")
                data[stem] = dict(
                    date=date,
                    table=table,
                    page=page,
                    raster_sha256=raster,
                    source_blake3=blake3(target.read_bytes()).hexdigest(),
                    columns=PATHS[table],
                    rows=rows,
                )
    if pins != manifest["sources"] or fingerprint(data) != manifest["answers"]:
        raise ValueError("Invalid input or answer set")
    (work / "truth.json").write_text(json.dumps(data, sort_keys=True) + "\n")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    prepare(cli.parse_args().work, json.loads(MANIFEST.read_bytes()))
