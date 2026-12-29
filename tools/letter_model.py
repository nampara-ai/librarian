"""The letter model of `ocr/spelling.rs`: the cost in bits of a letter after the five before
it, counted in web text of many languages.

    python tools/letter_model.py FOLDER MODEL

The texts, one file for each language, are those of `web_text.py`. All of the English text is
counted, and the first million and a half characters of every other language with a fifth of
its weight. Letters are small, and one digit stands for all. Nothing but costs of
sequences of up to six letters enters the model. Needs numpy."""

import collections
import pathlib
import struct
import sys
import zlib

import numpy as np

ORDER = 6
MOST = 1_500_000
WEIGHT = 0.2
# Sequences of more than four letters that a text has once are not counted.
LEAST = 2
# A sequence stays when its count times what it changes, in bits, comes to this.
WORTH = 10
FLOOR = 2.0**-13
STEPS = 8
BITS = 8
FOLD = str.maketrans("123456789\u2018\u2019\u201c\u201d\u2013\u2014\u00a0", "000000000''\"\"-- ")


def folded(text):
    return "".join(c.lower()[0] for c in text.translate(FOLD))


def alphabet(texts):
    """The 254 letters that are most frequent in any language."""
    share = {}
    for text in texts:
        own = collections.Counter(text[:600_000])
        size = sum(own.values())
        for c, n in own.items():
            if n / size > 2e-5 and c.isprintable() and c != " " and ord(c) < 0x2100:
                share[c] = max(share.get(c, 0), n / size)
    return " " + "".join(sorted(share, key=lambda c: (-share[c], c))[:253])


def summed(keys, counts):
    order = np.argsort(keys, kind="stable")
    keys, counts = keys[order], counts[order]
    first = np.flatnonzero(np.r_[True, keys[1:] != keys[:-1]])
    return keys[first], np.add.reduceat(counts, first)


def sequences(texts, letters):
    """The weighted counts of the sequences of one to six letters."""
    ids = np.zeros(0x3000, np.uint8)
    for i, c in enumerate(letters):
        ids[ord(c)] = i + 1
    lines = []
    for text, _ in texts:
        codes = np.frombuffer(text.encode("utf-32-le"), np.uint32)
        lines.append(ids[np.minimum(codes, len(ids) - 1)])
    counts = [None]
    for size in range(1, ORDER + 1):
        held = None
        for line, (_, weight) in zip(lines, texts, strict=True):
            key = np.zeros(len(line) - size + 1, np.int64)
            whole = np.ones(len(key), bool)
            for i in range(size):
                letter = line[i : len(line) - size + 1 + i]
                key = key << BITS | letter
                whole &= letter != 0
            key, n = np.unique(key[whole], return_counts=True)
            if size > 4:
                key, n = key[n >= LEAST], n[n >= LEAST]
            n = (n * weight).astype(np.float32)
            held = (key, n) if held is None else summed(np.r_[held[0], key], np.r_[held[1], n])
        counts.append(held)
    return counts


def shares(counts):
    """Witten-Bell shares and what is left for the letters that never followed."""
    seen, left = [None] * (ORDER + 1), [None] * (ORDER + 1)

    def find(table, key):
        at = np.searchsorted(table[0], key)
        at[at == len(table[0])] = 0
        return at, table[0][at] == key

    def share(size, key):
        at, known = find(seen[size], key)
        found = np.where(known, seen[size][1][at], FLOOR if size == 1 else 0.0)
        if size > 1 and not known.all():
            past = key[~known] >> BITS
            rest = np.ones(len(past))
            if left[size - 1] is not None and len(left[size - 1][0]):
                at, has = find(left[size - 1], past)
                rest[has] = left[size - 1][1][at[has]]
            shorter = key[~known] & ((1 << BITS * (size - 1)) - 1)
            found[~known] = rest * share(size - 1, shorter)
        return found

    key, n = counts[1]
    seen[1] = key, np.maximum(n / n.sum(), FLOOR)
    for size in range(2, ORDER + 1):
        key, n = counts[size]
        past = key >> BITS
        first = np.flatnonzero(np.r_[True, past[1:] != past[:-1]])
        kinds = np.diff(np.r_[first, len(past)])
        group = np.repeat(np.arange(len(first)), kinds)
        whole = np.add.reduceat(n, first)
        low = share(size - 1, key & ((1 << BITS * (size - 1)) - 1))
        high = (n + kinds[group] * low) / (whole[group] + kinds[group])
        kept = n >= LEAST
        if size > 2:
            kept &= n * np.abs(np.log2(high) - np.log2(low)) >= WORTH
        seen[size] = key[kept], high[kept]
        ours = np.bincount(group[kept], high[kept], len(first))
        lower = np.bincount(group[kept], low[kept], len(first))
        some = np.bincount(group[kept], minlength=len(first)) > 0
        rest = (1 - np.minimum(ours, 0.9999)) / np.maximum(1e-4, 1 - np.minimum(lower, 0.9999))
        left[size - 1] = past[first][some], np.clip(rest, 1e-4, 1)[some]
    left[ORDER] = np.zeros(0, np.int64), np.zeros(0)
    return seen, left, share


def varints(numbers):
    out = bytearray()
    for n in numbers.tolist():
        while n > 127:
            out.append(n & 127 | 128)
            n >>= 7
        out.append(n)
    return bytes(out)


def packed(letters, seen, left, share):
    def bits(v):
        return np.clip(np.round(-np.log2(v) * STEPS), 0, 255).astype(np.uint8)

    entries, body = 0, bytearray()
    for size in range(1, ORDER + 1):
        keys = np.union1d(seen[size][0], left[size][0])
        rest = np.zeros(len(keys), np.uint8)
        rest[np.searchsorted(keys, left[size][0])] = bits(left[size][1])
        entries += len(keys)
        body += struct.pack("<I", len(keys)) + varints(np.diff(np.r_[0, keys]))
        body += bits(share(size, keys)).tobytes() + rest.tobytes()
    head = letters.encode()
    whole = struct.pack("<I", len(head)) + head + struct.pack("<I", entries) + bytes(body)
    return entries, zlib.compress(whole, 9)


def main(folder, out):
    texts = []
    for path in sorted(pathlib.Path(folder).glob("*.txt")):
        english = path.stem == "eng_Latn"
        text = " ".join(path.read_text("utf-8").split("\n"))
        text = folded(f" {text if english else text[:MOST]} ")
        texts.append((text, 1.0 if english else WEIGHT))
    letters = alphabet([text for text, _ in texts])
    entries, data = packed(letters, *shares(sequences(texts, letters)))
    pathlib.Path(out).write_bytes(data)
    print(len(texts), "languages", entries, "sequences", len(data), "bytes")


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
