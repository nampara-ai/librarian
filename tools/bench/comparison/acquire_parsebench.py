#!/usr/bin/env python3
"""Acquire only v1 cases used in the Librarian tests. Verify every file."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import quote
import argparse
import hashlib
import json
import subprocess
import time

REVISION = "c09a5adbece6786e5c09eb7d9c012b22e83cadaa"
ROOT = "https://huggingface.co/datasets/llamaindex/ParseBench"
TREE = "https://huggingface.co/api/datasets/llamaindex/ParseBench/tree/" + REVISION
GROUPS = {"table": 503, "text_content": 506, "text_formatting": 476}

def retrieve(url):
    return subprocess.run(
        ["curl", "-qfsSL", "--max-time", "55", "--proto", "=https", url],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=True
    ).stdout

def tree(name=""):
    response = json.loads(retrieve(TREE + ("/docs/" + name + "?limit=1000" if name else "")))
    return {item["path"]: item for item in response}

def valid(buf, meta):
    if len(buf) != meta["size"]:
        return False
    if "lfs" in meta:
        return hashlib.sha256(buf).hexdigest() == meta["lfs"]["oid"]
    blob = f"blob {len(buf)}\0".encode() + buf
    return hashlib.sha1(blob).hexdigest() == meta["oid"]

def acquire(root, meta):
    rel = Path(meta["path"])
    assert not rel.is_absolute() and ".." not in rel.parts
    dest = root / rel
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists() and valid(dest.read_bytes(), meta):
        return True
    url = ROOT + "/resolve/" + REVISION + "/" + quote(str(rel))
    for attempt in range(3):
        try:
            buf = retrieve(url + ("" if attempt == 0 else "?download=true"))
            if valid(buf, meta):
                dest.write_bytes(buf)
                return True
        except subprocess.CalledProcessError:
            pass
        time.sleep(2**attempt)
    return False

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", type=Path)
    parser.add_argument("--threads", type=int, default=8)
    args = parser.parse_args()
    with ThreadPoolExecutor(max_workers=args.threads) as pool:
        top, tables, text = pool.map(tree, ["", "table", "text"])
        docs = tables | text
        needed = set()
        for g, n in GROUPS.items():
            name = g + ".jsonl"
            if not acquire(args.data, top[name]):
                raise SystemExit(f"Unable to verify labels for {g}")
            with (args.data / name).open() as handle:
                paths = {json.loads(row)["pdf"] for row in handle if row.strip()}
            assert len(paths) == n and all(p in docs for p in paths)
            needed.update(paths)
        assert len(needed) == len({Path(p).stem.casefold() for p in needed}) == 1010
        todo = [docs[p] for p in sorted(needed)]
        print("Downloading and verifying", len(todo), "files,", sum(x["size"] for x in todo), "bytes", flush=True)
        complete = 0
        for count, ok in enumerate(pool.map(lambda m: acquire(args.data, m), todo), 1):
            complete += ok
            if count % 50 == 0 or count == len(todo):
                print("Verified", complete, "of", count, flush=True)
        if complete != len(todo):
            raise SystemExit("Some downloads failed. Rerun to retry. Verified files are reused.")
if __name__ == "__main__":
    main()
