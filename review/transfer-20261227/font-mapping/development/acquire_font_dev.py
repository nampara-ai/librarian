"""Retrieve only the 165 ParseBench 2 financial *development* PDF inputs.

Pass an output directory. Requires Python 3.10+, curl, and development.tsv
next to this script. The local inventory contains PDF identities and font
diagnostics only. It is isolated from the parser. No annotations are fetched.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
import csv
import hashlib
import io
from pathlib import Path
import re
import subprocess
from urllib.parse import quote


INVENTORY = "c947c39e540deb2f3f768e08734083573f2da821c81fc8633add5676e721c86d"
SOURCE = "https://huggingface.co/datasets/llamaindex/ParseBench-2/resolve/v2.19/financial_tables/"


def document(path):
    """Apply the source family reduction from Galileo's frontier.py."""
    name = re.sub(r"^(?:annotated|blank|filled)__", "", Path(path).stem.lower())
    return re.sub(r"(?:[\s_-]*(?:page|pg|p)[\s_-]*\d+)+(?:[\s_-].*)?$", "", name) or name


def acquire(directory, item):
    name, size, digest = item["file"], int(item["bytes"]), item["sha256"]
    source = document(name)
    if Path(name).name != name or not name.endswith(".pdf") or item["source"] != source:
        raise ValueError("Unexpected PDF identifier")
    if not int(hashlib.sha256(source.encode()).hexdigest(), 16) % 2:
        raise ValueError("Out-of-scope document in development inventory")
    output = directory / name
    if output.exists():
        data = output.read_bytes()
    else:
        data = subprocess.check_output([
            "curl", "-qfsSL", "--proto", "=https", "--proto-redir", "=https",
            "--retry", "2", "--max-time", "60", "--max-filesize", str(size),
            SOURCE + quote(name)
        ])
    if not data.startswith(b"%PDF") or len(data) != size or hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Unexpected PDF bytes for {name}")
    if not output.exists():
        with output.open("xb") as f:
            f.write(data)
    return size


def main(root):
    inventory = Path(__file__).with_name("development.tsv").read_bytes()
    if hashlib.sha256(inventory).hexdigest() != INVENTORY:
        raise ValueError("Unexpected development inventory")
    items = list(csv.DictReader(io.StringIO(inventory.decode("utf-8")), delimiter="\t"))
    sources = {document(item["file"]) for item in items}
    if len(items) != 165 or len(sources) != 106:
        raise ValueError("Unexpected development split")
    directory = root / "financial_tables"
    directory.mkdir(exist_ok=True, parents=True)
    if {p.name for p in directory.iterdir()} - {item["file"] for item in items}:
        raise ValueError("Destination contains additional files")
    with ThreadPoolExecutor(max_workers=6) as pool:
        total = sum(pool.map(lambda item: acquire(directory, item), items))
    print(f"Verified {len(items)} development PDFs, {len(sources)} source stems, {total} bytes.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    main(parser.parse_args().directory)
