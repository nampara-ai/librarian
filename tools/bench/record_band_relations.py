"""Check optional PDF relations independently. Give record_band_transfer.py on PYTHONPATH.
Use --derive with a build predating the two relation fields, never for acceptance.
"""

import argparse
import json
import subprocess
from collections import Counter
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from record_band_transfer import LOCK


def required(doc, targets):
    words = doc["pages"][0]["words"]

    def span(item):
        text, left, right, y = item
        selected = {}
        for i, w in enumerate(words):
            b = w["bbox"]
            if abs(w["baseline"] - y) < 0.5 and left < b["x"] + b["w"] / 2 < right:
                selected[i] = b["x"]
        ordered = tuple(sorted(selected, key=selected.get))
        if " ".join(words[i]["text"] for i in ordered) != text:
            raise ValueError("Text disagrees with target")
        return ordered

    answers = {}
    for label, header, amount, held in targets:
        (idx,) = span(amount)
        if idx in answers:
            raise ValueError("Duplicate target amount")
        name = tuple(i for line in label for i in span(line))
        lines = [header] if isinstance(header[0], str) else header
        heading = tuple(i for line in lines for i in span(line))
        answers[idx] = None if held else (name, heading)
    return answers


def associations(table):
    """Collect ordered header word groups for every eligible one-word amount."""
    records = {r["row"]: r for r in table["records"]}
    columns = {c["col"]: c["header_cells"] for c in table["columns"]}
    source = {
        (c["row"], c["col"]): tuple(c.get("words", ()))
        for row in records.values()
        for c in row["cells"]
    }
    cells, complete = {}, {}
    for (i, j), ids in source.items():
        for idx in ids:
            if idx in cells:
                raise ValueError("Repeated word")
            cells[idx] = (i, j)
        if len(ids) != 1 or records[i]["role"] not in {"data", "total"}:
            continue
        stub = records[i].get("label_col")
        if stub == j or not (anchors := columns[j]):
            continue
        label = source.get((i, stub))
        parts = tuple(source.get(tuple(h)) for h in anchors)
        if label and parts[-1]:
            complete[ids[0]] = label, parts
    return cells, complete


def classify(association, proposal):
    """Compare IDs to the leaf and the full path. Stop on missing evidence."""
    if not association:
        return "incomplete"
    name, path = association
    label, heading = proposal
    if label != name:
        return "different"
    if heading == path[-1]:
        return "same"
    # Compare the longest known prefix. A mismatch in that prefix is definitive.
    stop = next((i for i, ids in enumerate(path) if not ids), len(path))
    prefix = tuple(idx for part in path[:stop] for idx in part)
    if prefix != heading[: len(prefix)]:
        return "different"
    if stop < len(path):
        return "incomplete"
    return "same" if prefix == heading else "different"


def inspect_page(report, truth, derive):
    counts = Counter(pages=1)
    ordinary, bands, unresolved, owned = {}, {}, set(), set()
    for table in report["tables"]:
        cells, complete = associations(table)
        if owned.intersection(cells):
            raise ValueError("Repeated word between tables")
        owned.update(cells)
        ordinary.update(complete)
        band = table.get("band")
        if not band:
            continue
        counts["observations"] += 1
        for ids in band["unpaired_labels"]:
            if not set(ids) <= cells.keys():
                raise ValueError("Foreign unpaired label")
        for idx in band["unresolved"]:
            if idx in unresolved or idx not in cells:
                raise ValueError("Invalid unresolved ID")
            unresolved.add(idx)
        for link in band["links"]:
            idx = link["amount"]
            proposal = tuple(link["label"]), tuple(link["header"])
            if idx in bands or not {idx, *proposal[0], *proposal[1]} <= cells.keys():
                raise ValueError("Foreign or duplicate link")
            bands[idx] = proposal
            relation = classify(complete.get(idx), proposal)
            if relation == "different":
                label, path = complete[idx]
                if label == proposal[0]:
                    counts["conflict_heading"] += 1
                elif classify((label, path), (label, proposal[1])) == "same":
                    counts["conflict_label"] += 1
                else:
                    counts["conflict_both_or_unconfirmed_header"] += 1
            if relation == "same" and complete[idx][1][-1] != proposal[1]:
                counts["same_by_full_path"] += 1
            counts[relation] += 1
            if not derive:
                counts["bad_address"] += int(link.get("amount_cell") != list(cells[idx]))
                counts["bad_relation"] += int(link.get("relation") != relation)
            true = truth.get(idx)
            counts[relation + ("_correct" if proposal == true else "_wrong")] += 1
            if relation == "different" and true and classify(complete[idx], true) == "same":
                counts["conflict_ordinary_correct"] += 1
    if set(bands) & unresolved:
        raise ValueError("Amount both linked and unresolved")
    counts["band_emitted"] = len(bands)
    counts["extraneous"] = len(bands.keys() - truth.keys())
    counts["extra_unresolved"] = len(unresolved - truth.keys())
    for idx, true in truth.items():
        a, b = ordinary.get(idx), bands.get(idx)
        if true is None:
            counts["held"] += 1
            counts["ordinary_held_linked"] += int(a is not None)
            counts["band_held_linked"] += int(b is not None)
            counts["ordinary_held_with_explicit_hold"] += int(a is not None and idx in unresolved)
            counts["ordinary_held_silent"] += int(
                a is not None and idx not in unresolved and b is None
            )
            counts["held_explicit"] += int(idx in unresolved)
            counts["held_silent"] += int(idx not in unresolved and b is None)
            continue
        status = classify(a, true)
        exact = status == "same"
        mismatch = status == "different"
        counts["eligible"] += 1
        counts["ordinary_correct"] += int(exact)
        counts["ordinary_wrong"] += int(mismatch)
        counts["ordinary_wrong_with_correct_band"] += int(mismatch and b == true)
        counts["ordinary_wrong_band_absent"] += int(mismatch and b is None)
        counts["ordinary_absent"] += int(status == "incomplete")
        counts["band_correct"] += int(b == true)
        counts["band_wrong_eligible"] += int(b is not None and b != true)
        counts["band_absent"] += int(b is None)
        counts["both_exact"] += int(exact and b == true)
        counts["ordinary_only"] += int(exact and b != true)
        counts["band_only"] += int(not exact and b == true)
        counts["neither_exact"] += int(not exact and b != true)
    return counts


def run(root, split, app, derive):
    data = (root / "truth.json").read_bytes()
    if sha256(data).hexdigest() != LOCK[split]:
        raise ValueError("Answer digest mismatch")
    cases = json.loads(data)
    folder = root / "layouts"
    events = [json.loads(s) for s in (folder / "librarian-parse.jsonl").read_text().splitlines()]
    if len(events) != len(cases) or {r["name"] for r in events} != cases.keys():
        raise ValueError("Incomplete parse")
    counts = Counter()
    for e in events:
        key = e["name"]
        info = e["result"]
        if (
            e["status"] != "parsed"
            or info["attempts"] != 1
            or info.get("note")
            or info.get("already_parsed")
        ):
            raise ValueError("Unexpected receipt")
        path = folder / (key + ".layout.json")
        raw = path.read_bytes()
        digest = blake3(raw).hexdigest()
        doc = json.loads(raw)
        source = blake3((root / "pdfs" / (key + ".pdf")).read_bytes()).hexdigest()
        if (
            digest != info["layout_blake3"]
            or doc["source_blake3"] != source
            or source != cases[key]["source"]
        ):
            raise ValueError("Source mismatch")
        cmd = [app, "records", path, "--check-bands", "--expect-layout", digest]
        report = json.loads(subprocess.check_output(cmd, timeout=45))  # noqa: S603
        if report["source_blake3"] != source or report["layout_blake3"] != digest:
            raise ValueError("Receipt mismatch")
        recovered = {
            t["element"]: [c for r in t["records"] for c in r["cells"]]
            for t in report["tables"]
            if t["records"]
        }
        base = {e["id"]: e["cells"] for e in doc["document"]["elements"] if e.get("cells")}
        if recovered != base:
            raise ValueError("Source-cell mismatch")
        counts.update(inspect_page(report, required(doc, cases[key]["targets"]), derive))
    return counts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("app")
    parser.add_argument("--derive", action="store_true")
    args = parser.parse_args()
    result = {s: run(args.root / s, s, args.app, args.derive) for s in LOCK}
    print(json.dumps(result, sort_keys=True, indent=2))
    if any(c["bad_address"] or c["bad_relation"] for c in result.values()):
        raise SystemExit("Metadata discrepancy")
