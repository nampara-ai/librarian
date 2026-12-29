"""The table of letter pairs of `parse/fluency.rs`: how often one letter follows another
in the words of 111 languages, and the limit that the languages of a script stay below.

    python tools/letter_pairs.py count FOLDER TABLE           counts the texts of a folder
    python tools/letter_pairs.py test FOLDER PAIRS TABLE...   false alarms and finds

The texts, one file for each language, are those of `web_text.py`. The first four fifths
of the lines of a text are counted, the last fifth is for tests. Nothing but frequencies
of pairs of letters enters the table."""

import collections
import functools
import math
import pathlib
import random
import struct
import sys
import unicodedata

UNIT = 22.0
UNSEEN = 11.5
FOREIGN = -0.4
# A pair that so few words have, or that costs more, is left out.
FEWEST = 3
DEAREST = 10.8
# Latin and Cyrillic letters of the same look, as in `fluency.rs`.
LATIN = "ăĕçÿæəëïaeopcxyijs"
CYRILLIC = "ӑӗҫӳӕәёїаеорсхуіјѕ"  # noqa: RUF001
TWINS = [
    (str.maketrans(LATIN, CYRILLIC), lambda c: c < "\u02b0"),
    (str.maketrans(CYRILLIC, LATIN), lambda c: "\u0400" <= c <= "\u052f"),
]
# First letter, last letter, number of the script.
SCRIPTS = [
    (0x41, 0x24F, 17), (0x250, 0x2AF, 17), (0x1E00, 0x1EFF, 17), (0x370, 0x3FF, 3),
    (0x1F00, 0x1FFF, 3), (0x400, 0x52F, 1), (0x590, 0x5FF, 5), (0xFB1D, 0xFB4F, 5),
    (0x600, 0x6FF, 0), (0x750, 0x77F, 0), (0x8A0, 0x8FF, 0), (0xFB50, 0xFDFF, 0),
    (0xFE70, 0xFEFF, 0), (0x900, 0x97F, 6), (0x980, 0x9FF, 7), (0xA00, 0xA7F, 8),
    (0xA80, 0xAFF, 9), (0xB00, 0xB7F, 10), (0xB80, 0xBFF, 11), (0xC00, 0xC7F, 12),
    (0xC80, 0xCFF, 13), (0xD00, 0xD7F, 14), (0xD80, 0xDFF, 15), (0xE00, 0xE7F, 19),
    (0x1000, 0x109F, 18), (0x10A0, 0x10FF, 4), (0x1200, 0x139F, 2), (0x1780, 0x17FF, 16),
]  # fmt: skip


@functools.lru_cache(None)
def script(c):
    return next((k for a, b, k in SCRIPTS if a <= ord(c) <= b), None)


@functools.lru_cache(None)
def letter(c):
    return c.isalpha() or unicodedata.category(c)[0] == "M"


@functools.lru_cache(None)
def dense(c):
    o = ord(c)
    ranges = ((0x3040, 0x30FF), (0x3400, 0x9FFF), (0xAC00, 0xD7AF), (0xF900, 0xFAFF))
    return any(a <= o <= b for a, b in ranges) or 0x20000 <= o <= 0x3FFFF


@functools.lru_cache(None)
def pointing(c):
    o = ord(c)
    return 0x591 <= o <= 0x5C7 or 0x64B <= o <= 0x65F or o in (0x640, 0x670)


def respelled(run):
    """A word of Latin and Cyrillic letters that can be written in one of the two."""
    if not all(any(other(c) for c in run) for _, other in TWINS):
        return run
    tries = ((run.translate(table), other) for table, other in TWINS)
    return next((word for word, other in tries if not any(map(other, word))), run)


def runs(word):
    """The runs of three or more letters of a word, as `fluency.rs` sees them."""
    if "@" in word or "://" in word or word.startswith("www."):
        return []
    word = "".join(c for c in unicodedata.normalize("NFKC", word) if not pointing(c))
    parts = "".join(c if letter(c) else " " for c in word.lower()).split(" ")
    return [respelled(r) for r in parts if len(r) >= 3 and not any(map(dense, r))]


def read(path):
    data = path.read_bytes()
    at = 0

    def number():
        nonlocal at
        at += 2
        return struct.unpack_from("<H", data, at - 2)[0]

    scripts, kinds, firsts = number(), number(), number()
    for _ in range(3 * scripts):
        number()
    limits = [number() / (16 * UNIT) for _ in range(kinds)]
    table = {}
    for first, count in [(chr(number()), number()) for _ in range(firsts)]:
        for _ in range(count):
            second, cost = struct.unpack_from("<HB", data, at)
            at += 3
            table[first, chr(second)] = cost / UNIT
    return table, limits


def weigh(words, table, limits=None, most=4000):
    """The mean margin below the limits (or without limits, the negative mean cost) and
    the number of pairs."""
    seen, pairs, margin = set(), 0, 0.0
    for word in words:
        if pairs >= most:
            break
        for run in runs(word):
            if run in seen:
                continue
            seen.add(run)
            before, last = "^", None
            for c in run:
                kind = script(c)
                mixed = last is not None and kind is not None and kind != last
                cost = UNSEEN if mixed else table.get((before, c), UNSEEN)
                if kind is not None:
                    pairs += 1
                    margin += (limits[kind] if limits else 0) - cost
                before, last = c, kind
            if last is not None:
                pairs += 1
                margin += (limits[last] if limits else 0) - table.get((before, "$"), UNSEEN)
    return margin / max(pairs, 1), pairs


def stretch(lines, rng, table, own, pairs=200):
    """The mean cost of the words in one script from a random place of a text."""
    start = rng.randrange(max(1, len(lines) - 200))
    words, count, seen = [], 0, set()
    for line in lines[start:]:
        for word in line.split():
            found = runs(word)
            if word in seen or not found or any(script(c) != own for r in found for c in r):
                continue
            seen.add(word)
            words.append(word)
            count += sum(len(r) + 1 for r in found)
            if count >= pairs:
                return -weigh(words, table)[0]
    return None


def count(folder, out):
    texts = {f.stem: f.read_text("utf-8").split("\n") for f in sorted(folder.glob("*.txt"))}
    total, words_with, main = collections.Counter(), collections.Counter(), {}
    for name, lines in texts.items():
        pairs, own = collections.Counter(), collections.Counter()
        for word in {w for line in lines[: len(lines) * 4 // 5] for w in line.split()}:
            for run in runs(word):
                kinds = {script(c) for c in run}
                if len(kinds) != 1 or None in kinds:
                    continue
                own.update(kinds)
                pairs.update(zip("^" + run, run + "$", strict=True))
        main[name] = own.most_common(1)[0][0]
        # Words in another script than that of the language are left out, and every
        # language counts the same within its script.
        kept = {
            (a, b): n for (a, b), n in pairs.items() if script(b if a == "^" else a) == main[name]
        }
        whole = sum(kept.values())
        for pair, n in kept.items():
            total[pair] += n / whole
            words_with[pair] += n
        print(name, len(lines), "lines", flush=True)
    sums = collections.Counter()
    for (first, _), n in total.items():
        sums[first] += n
    table = {}
    for (first, second), n in total.items():
        cost = -math.log(n / sums[first])
        if words_with[first, second] >= FEWEST and cost <= DEAREST:
            table[first, second] = round(cost * UNIT) / UNIT
    # The larger of the mean cost of the languages of a script + 0.5 and what 99 percent
    # of the stretches of its dearest language stay below - 0.2.
    costs = collections.defaultdict(list)
    for name, lines in texts.items():
        lines = lines[len(lines) * 3 // 5 : len(lines) * 4 // 5]
        rng = random.Random(name)  # noqa: S311 - a fixed seed
        found = (stretch(lines, rng, table, main[name]) for _ in range(150))
        found = sorted(cost for cost in found if cost is not None)
        if found:
            dear = found[int(len(found) * 0.99) - 1]
            costs[main[name]].append((sum(found) / len(found), dear))
    limits = []
    for kind in sorted({k for _, _, k in SCRIPTS}):
        own = costs.get(kind)
        mean = sum(m for m, _ in own) / len(own) if own else 3.5
        limits.append(max([mean + 0.5] + [dear - 0.2 for _, dear in own or []]))
    rows = collections.defaultdict(dict)
    for (first, second), cost in table.items():
        rows[first][second] = cost
    with out.open("wb") as o:
        o.write(struct.pack("<3H", len(SCRIPTS), len(limits), len(rows)))
        for entry in SCRIPTS:
            o.write(struct.pack("<3H", *entry))
        for limit in limits:
            o.write(struct.pack("<H", round(limit * 16 * UNIT)))
        for first in sorted(rows):
            o.write(struct.pack("<2H", ord(first), len(rows[first])))
        for first in sorted(rows):
            for second in sorted(rows[first]):
                o.write(struct.pack("<HB", ord(second), round(rows[first][second] * UNIT)))
    print(len(texts), "languages", len(table), "pairs", out.stat().st_size, "bytes")


def broken(words, name, rng):
    """The words as a font with a wrong character table would give them."""
    own = "".join(words)
    if sum(c.isascii() for c in own) > 0.6 * len(own):
        lower = [chr(c) for c in range(97, 123)]
        mixed = lower[:]
        rng.shuffle(mixed)
        shifted = {c: chr(ord(c) - 29) for c in map(chr, range(32, 127))}
        for kind, table in (
            ("numbers", shifted),
            ("shuffled", dict(zip(lower, mixed, strict=True))),
            ("next letter", dict(zip(lower, lower[1:] + lower[:1], strict=True))),
        ):
            if kind != "numbers":
                table |= {a.upper(): b.upper() for a, b in table.items()}
            yield kind, ["".join(table.get(c, c) for c in w) for w in words]
    page = {"Cyrl": "cp1251", "Grek": "cp1253", "Hebr": "cp1255", "Arab": "cp1256", "Thai": "cp874"}
    if page := page.get(name[4:8]):
        misread = [w.encode(page, "ignore").decode("latin-1") for w in words]
        yield "code page", [w for w in misread if w]


def test(folder, pairs, tables):
    tables = {path.name: read(path) for path in tables}
    false = {t: collections.defaultdict(list) for t in tables}
    found = {t: collections.defaultdict(list) for t in tables}
    for file in sorted(folder.glob("*.txt")):
        lines = file.read_text("utf-8").split("\n")
        lines = lines[len(lines) * 4 // 5 :]
        rng = random.Random(file.stem)  # noqa: S311 - a fixed seed
        for _ in range(60):
            words, n, seen = [], 0, set()
            for word in (
                w for x in lines[rng.randrange(max(1, len(lines) - 400)) :] for w in x.split()
            ):
                if n >= pairs:
                    break
                if word not in seen:
                    seen.add(word)
                    words.append(word)
                    n += sum(len(r) + 1 for r in runs(word))
            cases = [("sound", words), *broken(words, file.stem, rng)]
            for t, (table, limits) in tables.items():
                for kind, text in cases:
                    margin, n = weigh(text, table, limits)
                    if n >= 40:
                        (false[t][file.stem] if kind == "sound" else found[t][kind]).append(margin)
    for t in tables:
        wrong = {name: sum(m < FOREIGN for m in v) for name, v in false[t].items()}
        every = sum(map(len, false[t].values()))
        most = [(n, c) for n, c in collections.Counter(wrong).most_common(6) if c]
        print(f"{t}: sound text judged wrong {sum(wrong.values())} of {every} {most}")
        for kind, v in found[t].items():
            print(f"    {kind}: found {sum(m < FOREIGN for m in v)} of {len(v)}")


if __name__ == "__main__":
    work, folder, *rest = sys.argv[1:]
    folder = pathlib.Path(folder)
    if work == "count":
        count(folder, pathlib.Path(rest[0]))
    elif work == "test":
        test(folder, int(rest[0]), [pathlib.Path(p) for p in rest[1:]])
    else:
        sys.exit(__doc__)
