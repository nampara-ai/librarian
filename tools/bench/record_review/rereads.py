"""Map native word reread markers to financial records. Local review aid only.

Use one fresh private layout directory and its authentic parse log. The
optional detail output contains source IDs and cell addresses. Keep it private.
"""

import argparse
import json
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_audit import compare, require, unique  # noqa: E402


def inspect(layout, report):
    compare(layout, report, Counter())
    pages = {}
    marked = set()
    for page in layout["pages"]:
        p = page["number"]
        require(p not in pages and "words" in page)
        pages[p] = page["words"]
        for index, word in enumerate(pages[p]):
            flag = word.get("reread", False)
            require(isinstance(flag, bool))
            if flag:
                marked.add((p, index))
    require(len(pages) == len(report["pages"]))
    for info in report["pages"]:
        require(info["number"] in pages and info["words"] == len(pages[info["number"]]))
    linked, details = set(), []
    totals = Counter(layouts=1, marked_words=len(marked))
    for t in report["tables"]:
        p = t["page"]
        require(p in pages)
        hit = set()
        for row in t["records"]:
            for cell in row["cells"]:
                for index in cell.get("words", []):
                    require(type(index) is int and 0 <= index < len(pages[p]))
                    if (p, index) in marked:
                        hit.add((cell["row"], cell["col"]))
                        linked.add((p, index))
        totals["tables"] += 1
        totals["marked_tables"] += bool(hit)
        totals["marked_tables_without_warning"] += bool(hit and not t["review"])
        if hit:
            details.append(dict(page=p, element=t["element"], cells=sorted(hit)))
        for row in t["records"]:
            for f in row["figures"]:
                direct = bool(hit.intersection((row["row"], j) for j in f["parts"]))
                label = (row["row"], row["label_col"]) in hit
                heads = t["columns"][f["col"]]["header_cells"]
                heading = bool(hit.intersection(tuple(addr) for addr in heads))
                touched = direct or label or heading
                totals["figures"] += 1
                totals["marked_value"] += direct
                totals["marked_label"] += label
                totals["marked_heading"] += heading
                totals["affected_figures"] += touched
                totals["affected_without_warning"] += touched and not t["review"]
    totals["unlinked_marked_words"] += len(marked - linked)
    return totals, dict(
        source=report["source_blake3"],
        layout=report["layout_blake3"],
        cells=details,
        outside_tables=sorted(marked - linked),
    )


def audit(directory, cli, library):
    ledger = (directory / "librarian-parse.jsonl").read_text().splitlines()
    entries = [json.loads(line, object_pairs_hook=unique) for line in ledger]
    names = {f.name for f in directory.glob("*.layout.json")}
    require(len(names) == len(entries) > 0)
    total, details = Counter(), []
    for entry in entries:
        require(entry["status"] == "parsed")
        row = entry["result"]
        filename = entry["name"] + ".layout.json"
        require(filename in names)
        names.remove(filename)
        path = directory / filename
        require(not path.is_symlink())
        data = path.read_bytes()
        digest = blake3(data).hexdigest()
        require(digest == row["layout_blake3"])
        doc = json.loads(data, object_pairs_hook=unique)
        require(doc["source_blake3"] == row["source_blake3"])
        result = subprocess.run(
            [cli, "--library", library, "records", path, "--expect-layout", digest],
            capture_output=True,
            check=True,
            timeout=60,
        )
        records = json.loads(result.stdout, object_pairs_hook=unique)
        require(records["layout_blake3"] == digest == blake3(path.read_bytes()).hexdigest())
        counts, local = inspect(doc, records)
        total.update(counts)
        details.append(local)
    return total, details


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--librarian", required=True, type=Path)
    parser.add_argument("--details", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        totals, rows = audit(args.directory, args.librarian.resolve(strict=True), tmp)
        print(json.dumps(dict(counts=totals, details=rows if args.details else []), sort_keys=True))
