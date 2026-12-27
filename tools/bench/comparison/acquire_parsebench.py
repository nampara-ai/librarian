#!/usr/bin/env python3
"""Acquire only v1 cases used in the Librarian tests. Verify every file."""

import argparse
import hashlib
import json
import os
import subprocess
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.parse import quote

RESULTS = "201e7101eea84c7f04e5d71076c1e7b989a7a589"
DOCS = "2805a1d940f95a203e0ae4b88be9934f7765b3fc"
DIGEST = {
    "table": "ecd2e4e104b2adc75e849cb172758c0b87f554abcb207410534a9dd41775367f",
    "text": "638182b8a84b9fe7f62356963646c58bf065fb800d0ddb28c4114ba95064c612",
}


REVISION = "c09a5adbece6786e5c09eb7d9c012b22e83cadaa"
ROOT = "https://huggingface.co/datasets/llamaindex/ParseBench"
TREE = "https://huggingface.co/api/datasets/llamaindex/ParseBench/tree/"
GROUPS = {"table": 503, "text_content": 506, "text_formatting": 476}


def retrieve(url):
    return subprocess.run(
        ["curl", "-qfsSL", "--max-time", "55", "--proto", "=https", url],
        capture_output=True,
        check=True,
    ).stdout


def tree(name="", revision=REVISION):
    suffix = "/docs/" + name + "?limit=1000" if name else ""
    response = json.loads(retrieve(TREE + revision + suffix))
    return index_tree(response)


def index_tree(items):
    index = {item["path"]: item for item in items}
    if len(index) != len(items):
        raise ValueError("Duplicate path in upstream tree")
    return index


# SHA-256 of [path, size, LFS SHA-256 or Git blob ID] in path order at DOCS.
# Only the 1,010 inputs selected by the v1 labels participate.
OBJECTS = {
    "table": "fede1bd0b9020bd46fa880733766a794e792fbbe4456c355671fc06f9be5d45e",
    "text": "798e235599d16c9ecc5b5533f4deff39be3e8aca5d59df309d73cdb0dc28c8f1",
}


def verify_documents(data, cache, part, paths, *, fetch=False):
    dest = cache / (part + "-tree.json")
    if dest.is_symlink() or (dest.exists() and not dest.is_file()):
        raise ValueError("Invalid public document manifest path")
    missing = not dest.exists()
    if missing and not fetch:
        raise ValueError("Stage the archived document trees with --agentic first")
    docs = tree(part, DOCS) if missing else index_tree(json.loads(dest.read_bytes()))
    selected = [docs[str(p)] for p in sorted(paths)]
    identities = [[x["path"], x["size"], x.get("lfs", x)["oid"]] for x in selected]
    encoded = json.dumps(identities, separators=(",", ":")).encode()
    if hashlib.sha256(encoded).hexdigest() != OBJECTS[part]:
        raise ValueError(f"Unexpected archived {part} document manifest")
    if not all(valid((data / obj["path"]).read_bytes(), obj) for obj in selected):
        raise ValueError(f"PDF bytes differ from the archived {part} submission")
    if missing:
        install(dest, json.dumps(list(docs.values())).encode())


def valid(buf, meta):
    if len(buf) != meta["size"]:
        return False
    if "lfs" in meta:
        return hashlib.sha256(buf).hexdigest() == meta["lfs"]["oid"]
    blob = f"blob {len(buf)}\0".encode() + buf
    # The upstream Git object identifier is a checksum for small files.
    return hashlib.sha1(blob, usedforsecurity=False).hexdigest() == meta["oid"]


def install(dest, buf):
    # Never truncate existing files, including files from interrupted staging.
    with NamedTemporaryFile(dir=dest.parent) as out:
        out.write(buf)
        out.flush()
        os.link(out.name, dest)


def acquire(root, meta):
    rel = Path(meta["path"])
    if rel.is_absolute() or ".." in rel.parts or not rel.parts:
        raise ValueError("Invalid dataset path")
    dest = root / rel
    if dest.resolve() != dest:
        raise ValueError(f"Unexpected redirect for {rel}")
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        if not dest.is_file() or not valid(dest.read_bytes(), meta):
            raise ValueError(f"Check the existing file at {dest} before retrying")
        return True
    url = ROOT + "/resolve/" + REVISION + "/" + quote(str(rel))
    for attempt in range(3):
        try:
            buf = retrieve(url + ("" if attempt == 0 else "?download=true"))
            if valid(buf, meta):
                install(dest, buf)
                return True
        except subprocess.CalledProcessError:
            pass
        time.sleep(2**attempt)
    return False


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("data", type=Path)
    parser.add_argument("--threads", type=int, default=8)
    parser.add_argument(
        "--agentic", type=Path, help="Also stage the published predictions in this directory"
    )
    args = parser.parse_args()
    args.data = args.data.resolve()
    if not 1 <= args.threads <= 16:
        parser.error("Use 1 to 16 download threads")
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
            if len(paths) != n or not paths.issubset(docs):
                raise ValueError(f"Wrong document set for {name}")
            needed.update(paths)
        if len(needed) != 1010 or len({Path(p).stem.casefold() for p in needed}) != 1010:
            raise ValueError("Expected 1,010 unique document IDs")
        todo = [docs[p] for p in sorted(needed)]
        print(
            "Downloading and verifying",
            len(todo),
            "files,",
            sum(x["size"] for x in todo),
            "bytes",
            flush=True,
        )
        complete = 0
        for count, ok in enumerate(pool.map(lambda m: acquire(args.data, m), todo), 1):
            complete += ok
            if count % 50 == 0 or count == len(todo):
                print("Verified", complete, "of", count, flush=True)
        if complete != len(todo):
            raise SystemExit("Some downloads failed. Rerun to retry. Verified files are reused.")
    if args.agentic is not None:
        args.agentic.mkdir(mode=0o700, parents=True, exist_ok=True)
        for part, expected in DIGEST.items():
            paths = {path for path in needed if path.startswith("docs/" + part + "/")}
            verify_documents(args.data, args.agentic, part, paths, fetch=True)
            dest = args.agentic / ("nut" + part + ".jsonl")
            if dest.is_symlink() or (dest.exists() and not dest.is_file()):
                raise ValueError(f"Expected regular file at {dest}")
            exists = dest.exists()
            buf = (
                dest.read_bytes()
                if exists
                else retrieve(
                    "https://huggingface.co/datasets/llamaindex/"
                    f"ParseBench-results/resolve/{RESULTS}/results/nutrient_dws_agentic/{part}.jsonl"
                )
            )
            if hashlib.sha256(buf).hexdigest() != expected:
                raise ValueError(f"Unexpected public results for {part}")
            if not exists:
                install(dest, buf)


if __name__ == "__main__":
    main()
