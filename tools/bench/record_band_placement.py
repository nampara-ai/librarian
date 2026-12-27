"""NIOS printed row, amount and Dr./Cr. placement diagnostic. Use after pinned preparation."""

import argparse
import json
import subprocess
from collections import Counter
from pathlib import Path

import pymupdf
from blake3 import blake3
from record_band_relations import associations, classify

# Printed detail regions identified visually on the four known teaching pages.
# The numeric-only balance line beneath each region stays outside the score.
CROPS = {
    "nios08": (318, 489, 10, 211500),
    "nios16": (505, 682, 8, 100000),
    "nios18": (163, 497, 17, 203400),
    "nios20": (410, 685, 16, 157300),
}


def placement(pdf, stem):
    start, stop, count, total = CROPS[stem]
    with pymupdf.open(pdf) as doc:
        words = [
            (x, y, w)
            for x, y, _, _, w, *_ in doc[0].get_text("words")
            if 70 < x < 430 and start < y < stop
        ]
    intended = Counter()
    for x, y, token in words:
        if x < 250 or not token.isdigit():
            continue
        label = sorted((u, w) for u, v, w in words if u < 250 and abs(v - y) < 0.5)
        if not label:
            raise ValueError("Missing printed label")
        name = " ".join(v for _, v in label)
        intended[name, "Dr." if x < 340 else "Cr.", token] += 1
    if intended.total() != count:
        raise ValueError("Expected amount count mismatch")
    for side in ("Dr.", "Cr."):
        if sum(int(x) * n for (_, h, x), n in intended.items() if h == side) != total:
            raise ValueError("Unexpected control sum")
    return intended


def compare(folder, app, derive):
    result = {}
    events = [
        json.loads(s) for s in (folder / "layouts/librarian-parse.jsonl").read_text().splitlines()
    ]
    if len(events) != 6 or {e["name"] for e in events} != set(CROPS) | {"sss05", "sss06"}:
        raise ValueError("Unexpected page set")
    for event in events:
        key = event["name"]
        pdf = folder / "pdfs" / (key + ".pdf")
        gold = placement(pdf, key) if key in CROPS else None
        path = folder / "layouts" / (key + ".layout.json")
        data = path.read_bytes()
        digest = blake3(data).hexdigest()
        doc = json.loads(data)
        record = event["result"]
        if (
            event["status"] != "parsed"
            or record["attempts"] != 1
            or record.get("note")
            or record.get("already_parsed")
            or digest != record["layout_blake3"]
            or blake3(pdf.read_bytes()).hexdigest() != doc["source_blake3"]
        ):
            raise ValueError("Unexpected parse")
        args = [app, "records", path, "--check-bands", "--expect-layout", digest]
        report = json.loads(subprocess.check_output(args, timeout=45))  # noqa: S603
        if report["layout_blake3"] != digest or report["source_blake3"] != doc["source_blake3"]:
            raise ValueError("Receipt mismatch")
        tables = report["tables"]
        words = doc["pages"][0]["words"]
        links = Counter()
        counts = Counter(bands=0, linked=0, unresolved=0, unpaired_labels=0)
        for table in tables:
            band = table.get("band")
            if not band:
                continue
            cells, complete = associations(table)
            counts.update(
                bands=1,
                unresolved=len(band["unresolved"]),
                unpaired_labels=len(band["unpaired_labels"]),
            )
            for link in band["links"]:
                name = " ".join(words[i]["text"] for i in link["label"])
                side = words[link["header"][0]]["text"]
                amount = words[link["amount"]]["text"]
                links[name, side, amount] += 1
                idx = link["amount"]
                pair = tuple(link["label"]), tuple(link["header"])
                ordinary = complete.get(idx)
                relation = classify(ordinary, pair)
                counts["linked"] += 1
                counts[relation] += 1
                if relation == "same" and pair[1] != ordinary[1][-1]:
                    counts["same_by_full_path"] += 1
                if not derive and (
                    link.get("amount_cell") != list(cells[idx]) or relation != link.get("relation")
                ):
                    raise ValueError("Metadata discrepancy")
        if gold is not None:
            counts.update(
                target=gold.total(), exact=(gold & links).total(), extra=(links - gold).total()
            )
        result[key] = counts
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("app")
    parser.add_argument("--derive", action="store_true")
    args = parser.parse_args()
    compare(args.root, args.app, args.derive)
