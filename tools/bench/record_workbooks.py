"""Cross-format diagnostic on pinned annual filing workbooks.

Use the six groups' original .xlsx files and clean parse receipts for the
combined directory. A key is unique across the entire workbook, within scale.
Compare to numeric sheet values. Presentation rounding and period durations
remain interpretation risks. No case-level output or external requests.
"""

import argparse
import json
from collections import Counter, defaultdict
from datetime import datetime
from decimal import Decimal
from hashlib import sha256
from pathlib import Path
from shutil import copyfile

import record_external as primary
from blake3 import blake3
from openpyxl import load_workbook
from record_external_cached import overlap, projection
from record_external_errors import GROUPS
from record_external_visible import visible

# First trial, see review/records/EXTERNAL.md for the three accession lists.
EARLIER = {
    "aapl": "8166027e8f3096e2deffb681de0616dd07382d717110acdb13cfb5cee8d90758",
    "amzn": "27ad99b384e3ebc84dddffa9173e785c363f7e7351011047519135b95fbe90ec",
    "goog": "a6fc52da3c631ceb1113baa77f3c524406073589eaad82e5c11beebb95403779",
    "meta": "17379418ee54e23c0ff00a3bb4a32082867a3b561779f33969928855dfc91166",
    "dfin": "99398086aada0739112bb3f976298687135cfd89748a71252883709512dfcbc9",
    "dvn": "084ae35bff99be0792508a0f579d96f6eed3a8942ca8448aaa2b30d8744c5f35",
    "man": "2c06bdbc9171735a5ae657e10c6b60056e63641396460c5e7c0b9d2c181ce17a",
    "nov": "b87c5fdb62c436ee0daa3b3477bb2f3fee5ea44f023b1e5faf7c4cf641557da9",
    "orcl": "168073e0515b8ee5b8ad2ddf390282f1a02909f2f2db694b30964f1182843ef8",
    "msft": "58e54b14ca6280f4d5264c0569090f437000502ff20267e90593930757536f80",
    "nvda": "3c1e2ff77eda4f003d0d4babd2d1b38e996514e1170ccc41e9f32e9de3d25b8f",
    "aph": "7eff5fa507b5ced9ea6717e0cbdd050ff300260c3189062fcbf12b099e3a67d9",
    "ball": "058ffd5b131f4909a8889129231ac5272c2de53261192059b256865829a1f6c9",
    "oi": "976d7c68f6ff7c6b6d2904e8ec10586935d05dbca0c9356b8383fa40cbc9212f",
    "teva": "e206d7794b9798236ff595b388249bc3bd6a9c657fbd8a3622917c3051b03069",
    "wm": "72da17553dbdc97080752417c085c227dc77355143090efd849e4103e3629866",
    "wts": "83aae66b6576941732cec0f45cd23e8ca1b08d46766cb04e3caaebce655b43b4",
    "tsla": "80225aa03c11e7e34c0d204e40d8583e5f3b128f89f3b9995858955b66925ad3",
}


def files(earlier=False):
    if earlier:
        return {k: ("earlier", primary.WORKBOOK_UNIT["6"], v) for k, v in EARLIER.items()}
    manifest = {}
    for group, module in GROUPS.items():
        for key in module.GROUPS[group]:
            if key in manifest:
                raise ValueError("Issuer repeats")
            scale = "3" if group == "thousand" else "6"
            manifest[key] = group, primary.WORKBOOK_UNIT[scale], module.INPUTS[key][2]
    if len(manifest) != 90:
        raise ValueError("Incomplete manifest")
    return manifest


def date(value):
    if isinstance(value, str):
        try:
            return datetime.strptime(visible(value).replace(".", ""), "%b%d,%Y").date()
        except ValueError:
            return None
    return None


def reference(path, unit):
    values = defaultdict(list)
    workbook = load_workbook(path, data_only=True, read_only=True)
    try:
        for sheet in workbook:
            dates = {}
            for i, row in enumerate(sheet.values):
                if i == 0 and (not row or unit not in visible(row[0])):
                    break
                for col, x in enumerate(row[1:], start=1):
                    if i < 4 and (when := date(x)):
                        dates[col] = when
                    if col in dates and visible(row[0]) and type(x) in (float, int):
                        values[visible(row[0]), dates[col]].append(Decimal(str(x)))
    finally:
        workbook.close()
    return values


def observations(tables, unit):
    values = defaultdict(list)
    for table in tables:
        cells = [c for row in table["records"] for c in row["cells"]]
        if not any(unit in visible(c["text"]) for c in cells):
            continue
        for row in primary.index(table):
            for slot, (v, path) in row["fields"].items():
                dates = [when for part in path if (when := date(part))]
                if len(dates) != 1:
                    continue
                ok = row["declared_label"] and primary.diagnostic(row, slot, v, True).get("figures_strict")
                values[row["label"], dates[0]].append((v, bool(ok)))
    return values


def score(expected, values):
    hit, supported = set(), set()
    counts = Counter()
    for key, value in expected.items():
        seen = values[key]
        if not seen:
            counts["missing"] += 1
        elif len(seen) > 1:
            counts["ambiguous"] += 1
        elif value != seen[0][0]:
            counts["different_from_numeric_cell"] += 1
            counts["different_with_figure"] += seen[0][1]
        else:
            hit.add(key)
            if seen[0][1]:
                supported.add(key)
    counts.update(matched=len(hit), supported=len(supported))
    return counts, hit, supported


def audit(work, readers, earlier=False):
    manifest = files(earlier)
    raw = work / "raw"
    events = [json.loads(s) for s in (raw / "librarian-parse.jsonl").read_text().splitlines()]
    if sorted(e["name"] for e in events) != sorted(manifest):
        raise ValueError("Receipt inventory mismatch")
    sums = {
        k: {name: Counter() for name in ("coverage", "first", "second", "text_overlap", "figure_overlap")}
        for k in [*sorted({v[0] for v in manifest.values()}), "all"]
    }
    for event in events:
        key = event["name"]
        group, unit, pin = manifest[key]
        path = work / "input" / (key + ".xlsx")
        file_hash = blake3(path.read_bytes()).hexdigest()
        receipt = event["result"]
        layout = raw / (key + ".layout.json")
        digest = blake3(layout.read_bytes()).hexdigest()
        if (event["status"] != "parsed" or receipt["attempts"] != 1 or receipt.get("note")
                or receipt.get("already_parsed") or sha256(path.read_bytes()).hexdigest() != pin
                or receipt["source_blake3"] != file_hash or receipt["layout_blake3"] != digest):
            raise ValueError("Check original bytes, receipts and layouts")
        reference_keys = reference(path, unit)
        expected = {k: v[0] for k, v in reference_keys.items() if len(v) == 1}
        metrics = {"coverage": Counter(
            workbooks=1, eligible_books=int(bool(expected)), numeric_occurrences=sum(map(len, reference_keys.values())),
            unique_keys=len(expected), repeated_keys=len(reference_keys) - len(expected),
        )}
        by_key = []
        by_figure = []
        for name, reader in readers.items():
            tables = projection(reader, layout, digest, file_hash)
            numbers, hits, supported = score(expected, observations(tables, unit))
            metrics[name] = numbers
            by_key.append(hits)
            by_figure.append(supported)
        metrics["text_overlap"] = overlap(*by_key, len(expected))
        metrics["figure_overlap"] = overlap(*by_figure, len(expected))
        for bucket in (group, "all"):
            for category, counts in metrics.items():
                sums[bucket][category].update(counts)
    return sums


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    cli.add_argument("--prepare", type=Path)
    cli.add_argument("--earlier", action="store_true", help="Use the separate 18-workbook control")
    cli.add_argument("--first", type=Path)
    cli.add_argument("--second", type=Path)
    args = cli.parse_args()
    if args.prepare:
        folder = args.work / "input"
        folder.mkdir(parents=True)
        for key, (_, _, digest) in files(args.earlier).items():
            name = key + ".xlsx"
            copyfile(args.prepare / name, folder / name)
            if sha256((folder / name).read_bytes()).hexdigest() != digest:
                raise ValueError("Changed SEC workbook")
        return
    if not (args.first and args.second):
        cli.error("Supply two records executables")
    primary.norm = visible
    readers = {"first": args.first, "second": args.second}
    pins = {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}
    values = audit(args.work, readers, args.earlier)
    if pins != {k: sha256(v.read_bytes()).hexdigest() for k, v in readers.items()}:
        raise ValueError("Reader changed")
    print(json.dumps({"readers": pins, "groups": values}, indent=2))


if __name__ == "__main__":
    main()
