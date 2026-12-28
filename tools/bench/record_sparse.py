"""Replay the December sparse-ledger development set. See review/records."""
import argparse
import json
import subprocess
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path

from blake3 import blake3

MATRIX_SHA = "f2a69a63bb839d8992077350793327f4aa6582da763ef7175e68d739bd72ae05"
INPUT_SHA = "8efa2288f9a322464eac5857a4265de1b51fcdff675f27ae5ca7a4b6ac8189b0"


def require(ok):
    if not ok:
        raise ValueError("Ledger input, receipt or structural check failed")


def read(root, key, source):
    layouts = [json.loads(s) for s in (root / "librarian-parse.jsonl").read_text().splitlines()]
    entry, = [r for r in layouts if r["name"] == key]
    result = entry["result"]
    require(entry["status"] == "parsed" and result["attempts"] == 1 and not result.get("already_parsed"))
    path = root / (key + ".layout.json")
    layout = path.read_bytes()
    md = (root / (key + ".md")).read_bytes()
    require(result["source_blake3"] == blake3(source).hexdigest())
    require(result["layout_blake3"] == blake3(layout).hexdigest())
    data = json.loads(layout)
    require(data["source_blake3"] == result["source_blake3"])
    require(data["markdown_blake3"] == blake3(md).hexdigest())
    return path, result["layout_blake3"], data["document"], data["pages"], md


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "cases", "before", "after"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    truth = (args.cases / "expected.json").read_bytes()
    require(sha256(truth).hexdigest() == MATRIX_SHA)
    digest = sha256()
    sources = {}
    for pdf in sorted((args.cases / "pdfs").glob("*.pdf")):
        sources[pdf.stem] = pdf.read_bytes()
        digest.update(pdf.name.encode() + b"\0" + sha256(sources[pdf.stem]).digest())
    require(digest.hexdigest() == INPUT_SHA)
    counts = defaultdict(Counter)
    for key, rows in json.loads(truth).items():
        group = key.split("-")[-1]
        count = counts[group]
        count["inputs"] += 1
        _, _, doc, pages, md = read(args.before, key, sources[key])
        path, pin, new_doc, new_pages, new_md = read(args.after, key, sources[key])
        count["parse_changes"] += (doc, pages, md) != (new_doc, new_pages, new_md)
        report = json.loads(subprocess.check_output([
            args.binary, "records", path, "--expect-layout", pin, "--check-bands",
        ]))
        require(report["layout_blake3"] == pin)
        observed = Counter()
        for table in report["tables"]:
            words = new_pages[table["page"] - 1]["words"]
            band = table.get("band", {})
            count["active"] += bool(band)
            count["disagreements"] += "band_disagrees" in table["review"]
            count["unpaired_labels"] += len(band.get("unpaired_labels", []))
            count["unresolved"] += len(band.get("unresolved", []))
            for link in band.get("links", []):
                label = " ".join(words[i]["text"] for i in link["label"])
                heading = " ".join(words[i]["text"] for i in link["header"])
                observed[label, heading, words[link["amount"]]["text"]] += 1
        count["links"] += observed.total()
        # The two disrupted variants have no per-record ground truth.
        if group in {"grid", "band"}:
            gold = Counter((r[0], rows[0][col], value)
                           for r in rows[1:] for col, value in enumerate(r) if col and value)
            count["gold"] += gold.total()
            count["correct"] += (observed & gold).total()
            count["extra"] += (observed - gold).total()
    print(json.dumps(counts, sort_keys=True))


if __name__ == "__main__":
    main()
