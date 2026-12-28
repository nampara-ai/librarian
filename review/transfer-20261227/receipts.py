"""Rebuild the aggregate batch receipts from a completed private run."""
import json
from pathlib import Path


def collect(root):
    runs = {}
    for path in sorted(root.glob("*/*/receipt.json")):
        item = json.loads(path.read_text())
        if not item:
            continue  # fixed-input replay uses a completion marker
        rows = [
            json.loads(line)
            for line in (path.parent / "stdout").read_text().splitlines()
            if line.startswith("{")
        ]
        if item["code"] or item["count"] != len(rows):
            raise ValueError(f"Check incomplete parser batch {path}")
        item.update(
            input_pages=sum(row["pages"] for row in rows),
            attempts=sum(row.get("attempts", 0) for row in rows),
        )
        runs[path.parent.relative_to(root).as_posix()] = item
    if not runs:
        raise ValueError("No completed parser batches")
    return runs


if __name__ == "__main__":
    print(json.dumps(collect(Path("out")), indent=2))
