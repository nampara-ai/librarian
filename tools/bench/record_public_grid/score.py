"""Paired test over preselected source relations. No editing or re-segmentation of output."""

import hashlib
import json
import re
import subprocess
import sys
import unicodedata
from collections import Counter
from decimal import Decimal
from pathlib import Path

from blake3 import blake3

base = Path(__file__).resolve().parent


def sha(data):
    return hashlib.sha256(data).hexdigest()


def canonical(s):
    return "".join(
        unicodedata.normalize("NFKC", s)
        .casefold()
        .translate(str.maketrans("‐‑–−’", "----'"))
        .split()
    )


def number(s):
    s = "".join(unicodedata.normalize("NFKC", s).split()).replace("−", "-")
    if s.startswith("(") and s.endswith(")"):
        s = "-" + s[1:-1]
    if not re.fullmatch(r"-?\$?(?:[0-9]+|[0-9]{1,3}(?:,[0-9]{3})+)(?:\.[0-9]+)?", s):
        return None
    return Decimal(s.replace(",", "").replace("$", ""))


def head(text):
    t = canonical(text)
    if re.fullmatch(r"restated[0-9]{4}", t):
        return t[-4:]
    return t


def metrics(tables, fact):
    label = canonical(fact["label"])
    amount = Decimal(fact["amount"])
    header = canonical(fact["header"])
    counts = Counter()
    for t in tables:
        cols = {c["col"]: c for c in t["columns"]}
        header_cells = {
            (c["row"], c["col"])
            for row in t["records"]
            for c in row["cells"]
            if head(c["text"]) == header and c.get("colspan", 1) == 1
        }
        for row in t["records"]:
            cells = row["cells"]
            matches = [c for c in cells if canonical(c["text"]) == label]
            if len(matches) != 1:
                continue
            counts["row"] += 1
            values = {
                c["col"]: number(c["text"])
                for c in cells
                if c["col"] != matches[0]["col"] and c.get("colspan", 1) == 1
            }
            if amount in values.values():
                counts["pair"] += 1
            for col, v in values.items():
                if v is None:
                    continue
                if any(hc == col and hr < row["row"] for hr, hc in header_cells):
                    counts["placed" if v == amount else "conflict"] += 1
            if row.get("label_col") != matches[0]["col"]:
                continue
            for fig in row["figures"]:
                col = fig["col"]
                if not (col in fig["parts"] and col in cols):
                    continue
                if fig["header"] not in cols[col]["header_cells"]:
                    continue
                chain = zip(cols[col]["path"], cols[col]["header_cells"], strict=True)
                if not any(
                    head(item) == header
                    and tuple(anchor) in header_cells
                    and anchor[0] < row["row"]
                    and anchor[1] == col
                    for item, anchor in chain
                ):
                    continue
                counts[
                    "linked" if Decimal(fig["decimal"]) == amount else "linked_conflict"
                ] += 1
    # Conservatively require one placement and zero conflicting placements.
    out = {
        key: int(counts[key] > 0)
        for key in ["row", "pair", "conflict", "linked_conflict"]
    }
    out["placed"] = int(counts["placed"] == 1 and counts["conflict"] == 0)
    out["linked"] = int(counts["linked"] == 1 and counts["linked_conflict"] == 0)
    out["duplicate"] = int(counts["placed"] > 1)
    return out


def read(binary, dest, doc, expected):
    pdf = base / "input" / (doc + ".pdf")
    assert sha(pdf.read_bytes()) == expected["page_sha256"]
    layout = dest / (doc + ".layout.json")
    data = layout.read_bytes()
    h = blake3(data).hexdigest()
    inputs = blake3(pdf.read_bytes()).hexdigest()
    result = next(
        r
        for r in map(
            json.loads, (dest / "librarian-parse.jsonl").read_text().splitlines()
        )
        if r["name"] == doc
    )
    assert (
        result["status"] == "parsed"
        and result["result"]["layout_blake3"] == h
        and result["result"]["attempts"] == 1
        and not result["result"].get("already_parsed")
        and not result["result"].get("note")
    )
    r = subprocess.run(
        [
            binary,
            "--library",
            base / (binary.name + "-library"),
            "records",
            layout,
            "--expect-layout",
            h,
        ],
        capture_output=True,
        check=True,
        timeout=120,
    )
    export = json.loads(r.stdout)
    assert export["source_blake3"] == inputs and export["layout_blake3"] == h
    return export["tables"], dict(
        layout_blake3=h,
        records_sha256=sha(r.stdout),
        source_blake3=inputs,
        tables=len(export["tables"]),
        attempts=result["result"]["attempts"],
        note=result["result"].get("note"),
    )


def main():
    truth = (base / "truth.json").read_bytes()
    assert sha(truth) == (base / "LOCK").read_text().strip()
    spec = json.loads(truth)
    assert len(spec["facts"]) == 94
    sources = spec["sources"]
    result = {
        "truth_sha256": sha(truth),
        "scorer_sha256": sha(Path(__file__).read_bytes()),
        "sources": sources,
        "facts": 94,
        "runs": {},
    }
    ids = {}
    for binary in map(lambda s: Path(s).resolve(), sys.argv[1:]):
        name = binary.name
        dest = base / name
        summary = result["runs"][name] = {
            "binary_sha256": sha(binary.read_bytes()),
            "receipts": {},
            "by_source": {},
            "total": Counter(),
        }
        stats = ids[name] = {}
        for doc, meta in sources.items():
            tables, receipts = read(binary, dest, doc, meta)
            summary["receipts"][doc] = receipts
            score = summary["by_source"][doc] = Counter()
            for i, fact in enumerate(spec["facts"]):
                if fact["source"] != doc:
                    continue
                item = stats[i] = metrics(tables, fact)
                score.update(item)
                score["facts"] += 1
            summary["total"].update(score)
    a, b = ids.values()
    assert len(a) == len(b) == 94
    result["paired"] = {}
    for key in ["row", "pair", "placed", "linked"]:
        counts = Counter(
            ["both", "second_only", "first_only", "neither"][
                (1 - a[i][key]) + 2 * (1 - b[i][key])
            ]
            for i in a
        )
        # Index 1 means only the second arm hit, 2 means only the first.
        result["paired"][key] = {
            "both": counts["both"],
            "first_only": counts["first_only"],
            "second_only": counts["second_only"],
            "neither": counts["neither"],
        }
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
