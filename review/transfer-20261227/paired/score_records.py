"""Evaluate 'librarian records' on the fixed 48-file generated ledger pilot.

Run with the pilot directory, a binary, and its parse output containing
librarian-parse.jsonl and the 48 --words layouts. Print aggregate JSON.
"""
import argparse
import hashlib
import json
import subprocess
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path


PILOT = "8578c6a3a57bcf3bbc9d2c3b7a899d707adcaa74352cb0673c50e1444429aab0"
FLAT = {"office", "broadsheet", "terminal", "banded"}


def norm(text):
    return " ".join(text.casefold().split())


def center(word):
    box = word["bbox"]
    return box["x"] + box["w"] / 2, box["y"] + box["h"] / 2


def contains(rect, point):
    left, top, right, bottom = rect
    return left < point[0] < right and top < point[1] < bottom


def sources(cell_list, words):
    ids = [i for cell in cell_list for i in cell.get("words", [])]
    return [words[i] for i in ids if 0 <= i < len(words)] if all(
        0 <= i < len(words) for i in ids
    ) else []


def verified_header(doc, j, header_words):
    """Validate source positions against the generator's printed header rectangles."""
    boxes = doc["boxes"][0]
    left, top, right, bottom = boxes[j]
    pitch = bottom - top
    period_box = (left, top - pitch, right, top)
    group_box = period_box
    if doc["family"] not in FLAT:
        group_box = (boxes[j // 2 * 2][0], top - 2 * pitch,
                     boxes[j // 2 * 2 + 1][2], top - pitch)
    sector, currency, year = norm(" ".join(doc["heads"][j])).split()
    expected = [(sector, group_box), (currency, group_box), (year, period_box)]
    return len(header_words) == 3 and all(
        norm(word["text"]) == token and contains(rect, center(word))
        for word, (token, rect) in zip(header_words, expected)
    )


def score(doc, report, layout):
    if report["schema"] != "librarian-records-v1":
        raise ValueError("Unexpected records report schema")
    words = layout["pages"][0]["words"]
    boxes = {(r, c): box for r, row in enumerate(doc["boxes"])
             for c, box in enumerate(row)}
    targets = {rc: doc["data"][rc[0]][rc[1]] for rc in boxes}
    observations = defaultdict(list)
    counts = Counter(files=1, tables=len(report["tables"]))
    warned = False
    for table in report["tables"]:
        warned |= bool(table.get("review"))
        for flag in table.get("review", []):
            counts["table_" + flag] += 1
        band = table.get("band")
        if band:
            counts["tables_with_band"] += 1
            for link in band["links"]:
                counts["band_links_" + link["relation"]] += 1
        cells = {(c["row"], c["col"]): c for r in table["records"] for c in r["cells"]}
        columns = {c["col"]: c for c in table["columns"]}
        for row in table["records"]:
            label = cells.get((row["row"], row.get("label_col")), {})
            for figure in row["figures"]:
                counts["figures"] += 1
                parts = [cells.get((row["row"], j), {}) for j in figure["parts"]]
                evidence = sources(parts, words)
                matches = [rc for rc, box in boxes.items() if evidence and table["page"] == 1
                           and all(contains(box, center(w)) for w in evidence)]
                if len(matches) != 1 or any(not c.get("words") for c in parts):
                    counts["unlocated_figures"] += 1
                    continue
                key = matches[0]
                i, j = key
                column = columns.get(figure["col"], {})
                path = norm(" ".join(column.get("path", [])))
                header_ids = column.get("header_cells", [])
                headers = [cells.get(tuple(addr), {}) for addr in header_ids]
                account = norm(label.get("text", "")) == norm(doc["labels"][i])
                sector, currency, period = norm(" ".join(doc["heads"][j])).split()
                expected_path = " ".join((sector, currency, period))
                left, top, _, bottom = doc["boxes"][i][0]
                label_words = sources([label], words)
                label_ok = (
                    norm(" ".join(w["text"] for w in label_words)) == norm(doc["labels"][i])
                    and all(contains((0, top, left, bottom), center(w)) for w in label_words)
                )
                header_ok = bool(header_ids) and (
                    figure.get("header") == header_ids[-1]
                    and [norm(c.get("text", "")) for c in headers]
                    == [norm(p) for p in column.get("path", [])]
                    and verified_header(doc, j, sources(headers, words))
                )
                amount = Decimal(figure["decimal"]) * 100 == targets[key]
                full_path = path == expected_path
                flags = dict(amount=amount, account=account, sector=sector in path.split(),
                             currency=currency in path.split(), period=period in path.split(),
                             full_path=full_path, account_address=label_ok,
                             header_addresses=header_ok, data_role=row["role"] == "data")
                flags["complete"] = all(flags.values())
                observations[key].append(flags)
    counts["files_with_review"] = int(warned)
    for key, value in targets.items():
        found = observations[key]
        if value is None:
            counts["blanks"] += 1
            counts["blank_with_figure"] += int(bool(found))
            continue
        counts["targets"] += 1
        if len(found) != 1:
            counts["duplicate" if found else "missing"] += 1
            continue
        counts["unique_source"] += 1
        counts.update({name: int(flag) for name, flag in found[0].items()})
        if not found[0]["amount"]:
            counts["wrong_decimal"] += 1
        if value < 0:
            counts["negative_targets_located"] += 1
            counts["exact_negative"] += int(found[0]["amount"])
    counts["complete_files"] = int(
        counts["complete"] == counts["targets"] == counts["figures"]
        and counts["blank_with_figure"] == 0 and counts["tables"] == 1
    )
    if not counts["complete_files"]:
        counts["incomplete_files_with_review" if warned else "incomplete_files_without_review"] += 1
    return counts


def evaluate(corpus, program, layouts, check_bands):
    manifest = (corpus / "truth.json").read_bytes()
    if hashlib.sha256(manifest).hexdigest() != PILOT:
        raise ValueError("Unexpected pilot inventory")
    receipts = {}
    for line in (layouts / "librarian-parse.jsonl").read_text().splitlines():
        info = json.loads(line)
        if info.get("result") and info["result"].get("layout_blake3"):
            receipts[info["name"]] = info["result"]
    groups = defaultdict(Counter)
    for key, doc in json.loads(manifest).items():
        data = (corpus / "pdfs" / (key + ".pdf")).read_bytes()
        if hashlib.sha256(data).hexdigest() != doc["sha256"]:
            raise ValueError(f"Wrong PDF for {key}")
        receipt = receipts[key]
        layout_file = layouts / (key + ".layout.json")
        layout = json.loads(layout_file.read_bytes())
        cmd = [str(program.resolve()), "records", "--expect-layout", receipt["layout_blake3"]]
        if check_bands:
            cmd.append("--check-bands")
        report = json.loads(subprocess.check_output(cmd + [str(layout_file)]))
        if not (report["source_blake3"] == layout["source_blake3"] == receipt["source_blake3"]
                and report["layout_blake3"] == receipt["layout_blake3"]
                and Path(receipt["source"]).name == key + ".pdf"):
            raise ValueError(f"Receipt mismatch for {key}")
        result = score(doc, report, layout)
        for group in ["all", "layout_" + doc["family"], "variant_" + doc["variant"]]:
            groups[group].update(result)
    return groups


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("corpus", type=Path)
    cli.add_argument("program", type=Path)
    cli.add_argument("layouts", type=Path)
    cli.add_argument("--check-bands", action="store_true")
    print(json.dumps(evaluate(**vars(cli.parse_args())), indent=2, sort_keys=True))
