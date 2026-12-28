"""Post hoc diagnostic of the declared balance identity in the Type 1 trial.

The caller knows these statements specify opening + signed change = closing.
This relation is not inferred from the observed data, and never edits a value.
"""

import argparse
import json
import subprocess
import sys
import tempfile
from collections import Counter, defaultdict
from decimal import Decimal
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from trial import HEAD, LOCK

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_audit import compare, require, unique  # noqa: E402


def literal(text):
    stripped = text.replace(",", "")
    if stripped.startswith("(") and stripped.endswith(")"):
        stripped = "-" + stripped[1:-1]
    return Decimal(stripped)


def score(key, doc, report, stats):
    compare(doc, report, Counter())
    (table,) = report["tables"]
    (page,) = doc["pages"]
    require([c["path"] for c in table["columns"]] == [[name] for name in HEAD])
    for row, source in zip(table["records"][1:], key["grid"][1:], strict=True):
        stats["rows"] += 1
        expected = tuple(map(literal, source[1:]))
        require(expected[0] + expected[1] == expected[2])
        cells = {c["col"]: c for c in row["cells"]}
        require(cells[0]["text"] == source[0] and row["label_col"] == 0)
        figures = {f["col"]: f for f in row["figures"]}
        if sorted(figures) != [1, 2, 3] or len(row["figures"]) != 3:
            stats["incomplete_rows"] += 1
            continue
        values = tuple(Decimal(figures[c]["decimal"]) for c in (1, 2, 3))
        bad = values != expected
        fails = values[0] + values[1] != values[2]
        marked = any(
            page["words"][w].get("reread")
            for f in figures.values()
            for part in f["parts"]
            for w in cells[part]["words"]
        )
        stats["wrong_rows"] += bad
        stats["wrong_amounts"] += sum(a != b for a, b in zip(values, expected, strict=True))
        stats["reviewed_tables_rows"] += bool(table["review"])
        stats["marked_rows"] += marked
        stats["wrong_flagged_by_balance"] += bad and fails
        stats["correct_flagged_by_balance"] += not bad and fails
        stats["wrong_balanced"] += bad and not fails
        stats["wrong_balanced_unmarked_no_table_warning"] += int(
            bad and not fails and not marked and not table["review"]
        )


def run(root, directory, exe, library):
    raw = (root / "key.json").read_bytes()
    require(sha256(raw).hexdigest() == LOCK)
    keys = json.loads(raw)
    groups = defaultdict(Counter)
    lines = (directory / "librarian-parse.jsonl").read_text().splitlines()
    for line in lines:
        receipt = json.loads(line, object_pairs_hook=unique)
        name = receipt["name"]
        ref = keys.pop(name)
        path = directory / f"{name}.layout.json"
        content = path.read_bytes()
        digest = blake3(content).hexdigest()
        require(digest == receipt["result"]["layout_blake3"])
        doc = json.loads(content, object_pairs_hook=unique)
        require(doc["source_blake3"] == ref["source"] == receipt["result"]["source_blake3"])
        result = subprocess.run(
            [exe, "--library", library, "records", path, "--expect-layout", digest],
            capture_output=True,
            check=True,
            timeout=60,
        )
        report = json.loads(result.stdout, object_pairs_hook=unique)
        require(digest == report["layout_blake3"] == blake3(path.read_bytes()).hexdigest())
        score(ref, doc, report, groups[ref["variant"]])
    require(not keys)
    return groups


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument("directory", type=Path)
    p.add_argument("--librarian", required=True, type=Path)
    args = p.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        data = run(args.root, args.directory, args.librarian.resolve(strict=True), tmp)
        print(json.dumps(data, indent=2, sort_keys=True))
