"""The table of letter pairs of `parse/cipher/letters.rs`: the cost of a letter after
another in 51 languages, from the language profiles of langdetect.

    python tools/profile_pairs.py PROFILES TABLE

PROFILES is the folder `langdetect/profiles` of the source package of langdetect 1.0.9."""

import collections
import json
import math
import pathlib
import struct
import sys
import zlib

# Written without letter pairs that would tell anything.
LEFT_OUT = {"zh-cn", "zh-tw", "ja", "ko"}
LATIN = "abcdefghijklmnopqrstuvwxyz"
# The steps of a bit, and the weight of the single letters.
UNIT = 12
WEIGHT = 20


def table(path: pathlib.Path) -> bytes:
    counts: collections.Counter[str] = collections.Counter()
    for piece, count in json.loads(path.read_text(encoding="utf-8"))["freq"].items():
        counts[piece.lower()] += count
    single = {c: n for c, n in counts.items() if len(c) == 1 and c != " "}
    least = sum(single.values()) * 2e-5
    letters = {c for c, n in single.items() if n > least and c.isprintable()}
    if path.name == "en":
        letters |= set(LATIN)
    alphabet = "".join(sorted(letters))
    # The blank stands for the edge of a word.
    signs = " " + alphabet
    size = len(signs)
    pairs = [[counts.get(a + b, 0) for b in signs] for a in signs]
    column = [sum(row[b] for row in pairs) for b in range(size)]
    total = sum(column)
    costs = bytearray()
    for row in pairs:
        seen = sum(row)
        for b in range(size):
            alone = WEIGHT * (column[b] + 1) / (total + size)
            share = (row[b] + alone + 0.002 * seen / size) / (seen * 1.002 + WEIGHT)
            costs.append(min(255, round(-math.log2(max(share, 1e-9)) * UNIT)))
    text = alphabet.encode()
    return struct.pack("<2sHH", path.name[:2].encode(), size, len(text)) + text + costs


def main() -> None:
    folder, target = map(pathlib.Path, sys.argv[1:])
    paths = sorted(p for p in folder.iterdir() if p.name not in LEFT_OUT)
    tables = [table(p) for p in paths]
    raw = struct.pack("<H", len(tables)) + b"".join(tables)
    target.write_bytes(zlib.compress(raw, 9))
    print(len(tables), "languages", target.stat().st_size, "bytes")


main()
