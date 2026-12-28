"""Produce a deterministic structured-cell test independent of any extractor."""

import argparse
import csv
import hashlib
import html
import json
import re
from collections import Counter
from decimal import Decimal
from pathlib import Path

FREECAD = Path("/usr/share/freecad/Mod/CAM/Data/Threads")
CATALOG = (
    "imperial-external-2A",
    "imperial-external-3A",
    "imperial-internal-2B",
    "imperial-internal-3B",
    "metric-external-4G6G",
    "metric-external-6G",
    "metric-internal-6H",
)
GROUPS = (
    (
        "energy",
        "Station",
        ("Jan kWh", "Apr kWh", "Jul kWh", "Oct kWh"),
        (
            "North field",
            "Export bus",
            "Rotor link",
            "South array",
            "Well pump",
            "Grid return",
            "Heat loop",
            "Control supply",
        ),
    ),
    (
        "science",
        "Solute",
        ("Run A (mg)", "Run B (mg)", "Run C (mg)", "Run D (mg)"),
        (
            "Acetate",
            "Malate",
            "Tartrate",
            "Chloride",
            "Phosphate",
            "Sulfate",
            "Sodium",
            "Calcium",
        ),
    ),
    (
        "budget",
        "Department",
        ("2023", "2024", "2025", "2026"),
        (
            "Travel",
            "Intake",
            "Storage",
            "Operations",
            "Materials",
            "Facilities",
            "Contract labor",
            "Training",
        ),
    ),
    (
        "survey",
        "Monitoring point",
        ("Easting", "Northing", "Elevation", "Offset"),
        (
            "Bluff edge",
            "Old school",
            "Main road",
            "Creek crossing",
            "Mill lot",
            "Lower dam",
            "Northern weir",
            "Pasture gate",
        ),
    ),
)
PROFILES = (
    "scale0",
    "scale1",
    "scale2",
    "scale3",
    "scale4",
    "mixed",
    "identifiers",
    "damaged",
    "no-values",
)
BROKEN = (
    "11.2kW?",
    "6 kg per",
    "4..010",
    "--5",
    "8.90.04",
    "7/3?",
    "1,12,0",
    "2.4e+",
    "3.20−+",
    "0.O15",
    "(16.3",
    "1 2.0X",
    "9.#",
    "3±2kg",
    "1.2.3",
    "2.1 m^",
)
STATUS = (
    "pending",
    "n/a",
    "at gate",
    "class B",
    "missing",
    "see above",
    "hold",
    "failed",
)
SEED = b"independent-cell-spring-4-2026-12-27"


def dump(value):
    return (
        json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
        + "\n"
    ).encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def scalar(domain, profile, r, c):
    # Derive the quantity before applying typography. Paired stubs carry the same values.
    k = (r - 1) * 4 + c - 1
    scale = int(profile[-1]) if profile.startswith("scale") else (k + r) % 5
    token = f"{domain}/{profile}/{r}/{c}".encode()
    sample = int.from_bytes(hashlib.sha256(SEED + token).digest()[:6], "big")
    units = sample % (997 * 10**scale) + 1
    if k % 7 == 2:
        units = (1 + sample % 50) * 10**scale
    if k in (0, 9):
        units = 0
    if k == 19:
        units = 1
    if profile == "mixed" and k == 23:
        units = 9007199254740993 * 10**scale + 1
    unsigned = format(Decimal(units).scaleb(-scale), "f")
    kind = k % 8
    negative = kind in (1, 3, 6)
    printed = unsigned
    if profile == "mixed" and k in (4, 6, 17, 28):
        unsigned = format(Decimal(10000 + k) + Decimal(unsigned), f".{scale}f")
        printed = format(Decimal(unsigned), f",.{scale}f")
    raw = {
        1: "-" + printed,
        3: "−" + printed,
        5: "+" + printed,
        6: "(" + printed + ")",
    }.get(kind, printed)
    return raw, "quantity", ("-" if negative else "") + unsigned


def make_fake(domain, title, headings, labels, stub, profile):
    heading = [title, *headings]
    if profile == "identifiers":
        heading[1:3] = ["Account ID", "Cohort year"]
    if profile == "no-values":
        heading = ["Reference", "Serial number", "Date", "Status", "Result"]
    data = []
    for r, name in enumerate(labels, 1):
        if profile == "no-values":
            name = str(4100 + r) if r % 2 else f"Group {r // 2}"
        if stub == "numbered":
            name = f"{r + 10}. {name}"
        row = [(name, "stub", None)]
        for c in range(1, 5):
            if profile in ("identifiers", "no-values") and c == 1:
                code = f"{r:06}" if r % 2 else str(17100310 + r)
                cell = (code, "identifier", None)
            elif profile == "identifiers" and c == 2:
                cell = (str(1992 + r), "year", None)
            elif profile == "no-values":
                cell = {
                    2: (f"2024-03-{r:02}", "date", None),
                    3: (STATUS[r - 1], "status", None),
                    4: ("", "blank", None)
                    if r % 2
                    else (BROKEN[r - 1], "damaged", None),
                }[c]
            elif profile == "damaged" and (c + r) % 2 == 0:
                cell = (BROKEN[(r - 1) * 2 + (c - 1) // 2], "damaged", None)
            else:
                cell = scalar(domain, profile, r, c)
            row.append(cell)
        data.append(row)
    return (
        {"family": "synthetic", "domain": domain, "stub": stub, "profile": profile},
        heading,
        data,
    )


def real_data(folder):
    for name in CATALOG:
        path = folder / f"{name}.csv"
        raw = path.read_bytes()
        heading, *rows = csv.reader(raw.decode("utf-8-sig").splitlines())
        assert (
            heading[0] == "name"
            and heading[1] in ("tpi", "pitch")
            and heading[2] in ("class", "tol")
        )
        data = []
        for row in rows:
            assert len(row) == len(heading)
            line = []
            for col, value in enumerate(row):
                value = value.strip()
                if col in (0, 2):
                    line.append((value, "stub" if col == 0 else "category", None))
                else:
                    assert re.fullmatch(r"[0-9]+(?:\.[0-9]{1,4})?", value)
                    line.append((value, "quantity", value))
            data.append(line)
        info = {
            "family": "freecad",
            "domain": name,
            "stub": "catalogue",
            "profile": name.split("-")[0],
            "source": path.name,
            "source_sha256": sha(raw),
        }
        yield info, heading, data


def generate(root, freecad):
    inputs = root / "inputs"
    inputs.mkdir(parents=True)
    manifests = []
    cases = [
        make_fake(*domain, stub, profile)
        for domain in GROUPS
        for stub in ("plain", "numbered")
        for profile in PROFILES
    ]
    cases.extend(real_data(freecad))
    for i, (tags, heading, rows) in enumerate(cases, 1):
        key = f"q{i:03}"
        grid = [[(h, "header", None) for h in heading], *rows]
        lines = [
            '<!doctype html><html><head><meta charset="utf-8"></head><body><table>'
        ]
        for n, row in enumerate(grid):
            assert len(row) == len(heading)
            cell = "th" if n == 0 else "td"
            lines.append(
                "<tr>"
                + "".join(f"<{cell}>{html.escape(v)}</{cell}>" for v, _, _ in row)
                + "</tr>"
            )
        lines.append("</table></body></html>")
        blob = ("\n".join(lines) + "\n").encode()
        (inputs / f"{key}.html").write_bytes(blob)
        manifests.append({"id": key, **tags, "html_sha256": sha(blob), "grid": grid})
    truth = dump(manifests)
    (root / "truth.json").write_bytes(truth)
    summary = {}
    for family in ["synthetic", "freecad"]:
        docs = [d for d in manifests if d["family"] == family]
        cells = [cell for doc in docs for row in doc["grid"] for cell in row]
        summary[family] = {
            "tables": len(docs),
            "classes": dict(Counter(kind for _, kind, _ in cells)),
            "scale": dict(
                Counter(len(v.partition(".")[2]) for _, _, v in cells if v is not None)
            ),
        }
    print(dump({"sha256": sha(truth), "groups": summary}).decode(), end="")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("directory", type=Path)
    ap.add_argument("--catalogue", type=Path, default=FREECAD)
    args = ap.parse_args()
    generate(args.directory, args.catalogue)
