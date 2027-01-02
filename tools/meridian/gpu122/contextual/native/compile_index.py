"""Compile all words once using the same binary64 normalization as the Python policy."""

import argparse
import gzip
import hashlib
import json
import math
import struct
import sys
import tempfile
import unicodedata
from pathlib import Path
from zipfile import ZipFile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ranker import GLOVE, WORDNET, verify  # noqa: E402

BUCKETS = 1 << 16
MAGIC = b"MERIDN01"
ENTRY = struct.Struct("<HBI")
VECTOR = struct.Struct("<50d")


def bucket(token):
    value = 2166136261
    for byte in token:
        value = ((value ^ byte) * 16777619) & 0xFFFFFFFF
    return (value ^ (value >> 16)) & 65535


def properties():
    folds = []
    ranges = []
    for i in range(128, 0x110000):
        c = chr(i)
        if c.casefold() != c:
            folds.append((i, c.casefold()))
        if c.isalpha():
            if ranges and ranges[-1][1] + 1 == i:
                ranges[-1][1] = i
            else:
                ranges.append([i, i])
    return dict(
        folds=folds,
        letters=ranges,
        unicode=unicodedata.unidata_version,
        wordnet=WORDNET,
        glove=GLOVE,
        compensated=sys.version_info >= (3, 12),
    )


def vocabulary(path):
    words = set()
    with ZipFile(path) as z:
        for pos in ("noun", "verb", "adj", "adv"):
            for name in ("index." + pos, pos + ".exc"):
                with z.open("wordnet/" + name) as rows:
                    for line in rows:
                        if not line.startswith(b" ") and line.strip():
                            token = line.split(maxsplit=1)[0]
                            if token.isalpha():
                                words.add(token)
    return words


def build(wordnet, glove, dest):
    verify(wordnet, WORDNET)
    verify(glove, GLOVE)
    vocab = vocabulary(wordnet)
    total = [0.0] * 50
    with gzip.open(glove) as f:
        count, dims = map(int, next(f).split())
        if dims != 50 or count != 400000:
            raise ValueError("Expected 400000 vectors of dimension 50")
        for _ in range(50000):
            for j, v in enumerate(next(f).split()[1:]):
                total[j] += float(v)
    mean = [x / 50000 for x in total]
    pages = [bytearray() for _ in range(BUCKETS)]
    seen = set()
    with gzip.open(glove) as f:
        next(f)
        for rank, line in enumerate(f):
            token, data = line.split(b" ", 1)
            if token in seen:
                raise ValueError("Duplicate vector")
            seen.add(token)
            shifted = [v - s for v, s in zip(map(float, data.split()), mean, strict=True)]
            length = math.hypot(*shifted)
            if not length:
                raise ValueError("Zero vector")
            page = pages[bucket(token)]
            page.extend(ENTRY.pack(len(token), token in vocab, rank))
            page.extend(token)
            page.extend(VECTOR.pack(*(x / length for x in shifted)))
    if len(seen) != count:
        raise ValueError("Missing vectors")
    for token in sorted(vocab - seen):
        page = pages[bucket(token)]
        page.extend(ENTRY.pack(len(token), 1, 0xFFFFFFFF))
        page.extend(token)
    meta = json.dumps(properties(), sort_keys=True, separators=(",", ":")).encode()
    header = bytearray(MAGIC + struct.pack("<I", len(meta)) + meta)
    end = 0
    for page in pages:
        end += len(page)
        header.extend(struct.pack("<I", end))
        header.extend(hashlib.sha256(page).digest())
    header.extend(hashlib.sha256(header).digest())
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        output = Path(tmp) / "index"
        with output.open("wb") as f:
            f.write(header)
            f.writelines(pages)
        dest.hardlink_to(output)
    print(f"{len(seen)} vectors, {len(vocab)} lemmas, {dest.stat().st_size} bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("wordnet", type=Path)
    parser.add_argument("glove", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    build(args.wordnet, args.glove, args.output)
