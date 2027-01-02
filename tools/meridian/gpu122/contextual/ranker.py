"""Conservative, label-free ranking of optical word hypotheses, grouped by source photo."""

import gzip
import hashlib
import math
import string
from collections import Counter, defaultdict
from itertools import permutations
from pathlib import Path
from zipfile import ZipFile

WORDNET = "cbda5ea6eef7f36a97a43d4a75f85e07fccbb4f23657d27b4ccbc93e2646ab59"
GLOVE = "5c55f98957aa9fed8d2ac5fb1dcff57af3b23c5a3ee7af3f7945f8d49198eb24"


def key(t):
    return " ".join(t.split()).casefold()


def distance(a, b):
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        curr = [i]
        for j, y in enumerate(b, 1):
            curr.append(min(curr[-1] + 1, prev[j] + 1, prev[j - 1] + int(x != y)))
        prev = curr
    return prev[-1]


def base(row):
    i = row["chosen"]
    return row["views"][i][0] if i is not None else ""


def verify(path, pin):
    with Path(path).open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != pin:
            raise ValueError(f"Unexpected resource digest for {path}")


class Language:
    """Keep the full word index and only the vectors requested by the current inputs."""

    def __init__(self, wordnet, glove, requested):
        verify(wordnet, WORDNET)
        verify(glove, GLOVE)
        self.vocab = set()
        with ZipFile(wordnet) as z:
            for pos in ("noun", "verb", "adj", "adv"):
                for resource in ("index." + pos, pos + ".exc"):
                    with z.open("wordnet/" + resource) as rows:
                        for line in rows:
                            if line.startswith(b" ") or not line.strip():
                                continue
                            lemma = line.split(maxsplit=1)[0]
                            if lemma.isalpha():
                                self.vocab.add(lemma.decode("ascii"))
        self.rank = {}
        vectors = {}
        # Remove the mean direction of common words to reduce frequency effects.
        with gzip.open(glove) as stream:
            count, dims = map(int, next(stream).split())
            total = [0.0] * dims
            for order, line in enumerate(stream):
                token, data = line.split(b" ", 1)
                word = token.decode("utf-8")
                self.rank[word] = order
                if order < 50000 or word in requested:
                    vector = list(map(float, data.split()))
                    if order < 50000:
                        for j, number in enumerate(vector):
                            total[j] += number
                    if word in requested:
                        vectors[word] = vector
            if order + 1 != count:
                raise ValueError("Incomplete vector file")
        self.vectors = {}
        for word, vector in vectors.items():
            shifted = [v - s / 50000 for v, s in zip(vector, total, strict=True)]
            length = math.hypot(*shifted)
            if length:
                self.vectors[word] = [x / length for x in shifted]

    def known(self, word):
        return word in self.vocab or any(
            word.endswith(suffix) and word[: -len(suffix)] + tail in self.vocab
            for suffix, tail in (
                ("s", ""),
                ("es", ""),
                ("ies", "y"),
                ("ing", ""),
                ("ing", "e"),
                ("ed", ""),
                ("ed", "e"),
            )
        )

    def cosine(self, a, b):
        if a not in self.vectors or b not in self.vectors:
            return 0.0
        return sum(x * y for x, y in zip(self.vectors[a], self.vectors[b], strict=True))


def requested_words(rows, evidence):
    words = set()
    for r in rows:
        words.add(key(base(r)).strip(",.:-"))
        for t, _ in evidence[r["id"]]["beam"]:
            words.add(key(t))
    return words


def distinct(a, b):
    """Permit slight overlaps from padded boxes, exclude duplicates and nested crops."""
    x, y, r, s = a
    left, k, u, v = b
    overlap = max(0, min(r, u) - max(x, left)) * max(0, min(s, v) - max(y, k))
    return overlap < 0.2 * min((r - x) * (s - y), (u - left) * (v - k))


def peers(row, group):
    found = {}
    for other in group:
        if not distinct(row["box"], other["box"]):
            continue
        term = key(base(other)).strip(",.:-")
        if term.isalpha():
            votes = sum(key(t).strip(",.:-") == term for t, _ in other["views"])
            found[term] = max(votes, found.get(term, 0))
    return found


def joins(group, evidence, lang):
    """Test both reading directions across separated, vertically aligned lettering.

    Both extensions must be present in the beams. A lexical bridge can support the
    pair, but the missing middle of a word is never emitted.
    """
    edges = defaultdict(set)
    for a, b in permutations(group, 2):
        first, last = base(a), base(b)
        if not all(
            t.isascii() and t.isalpha() and t.isupper() and len(t) >= 3 for t in (first, last)
        ):
            continue
        x, y, r, s = a["box"]
        left, k, u, v = b["box"]
        if (
            min(s, v) - max(y, k) < 0.6 * max(s - y, v - k)
            or (x < u and left < r)
            or max(x - u, left - r) > 3 * min(s - y, v - k)
        ):
            continue
        left, right = a["id"], b["id"]
        for w, p in evidence[left]["beam"]:
            if not (w.startswith(first) and w.isalpha() and len(w) == len(first) + 1 and p >= 0.30):
                continue
            for h, q in evidence[right]["beam"]:
                if not (h.endswith(last) and h.isalpha() and len(h) == len(last) + 1 and q >= 0.30):
                    continue
                if (
                    sum(key(w) + c + key(h) in lang.rank for c in ("", *string.ascii_lowercase))
                    == 1
                ):
                    edges[left].add((right, w, h))
                    edges[right].add((left, h, w))
    return {
        uid: word
        for uid, options in edges.items()
        if len(options) == 1
        for neighbor, word, _ in options
        if len(edges[neighbor]) == 1
    }


def stem_consensus(old, alternatives):
    """An i/l ambiguity can resolve to a unique minimum-edit spelling across lengths."""
    words = {key(t) for t, _ in alternatives if t.isascii() and t.isalpha()}
    if not old.isalpha() or len(words) < 3 or len({len(t) for t in words}) < 2:
        return None
    costs = {t: sum(distance(t, x) for x in words) for t in words}
    best = [t for t, c in costs.items() if c == min(costs.values())]
    if len(best) != 1 or len(best[0]) != len(old):
        return None
    delta = [{a, b} for a, b in zip(key(old), best[0], strict=True) if a != b]
    return best[0] if delta == [{"i", "l"}] else None


def reasons(row, group, record, lang, link, recrops):
    """Use original context throughout. A decision never becomes a neighbor's evidence."""
    original = base(row)
    old = key(original)
    votes = Counter(key(t) for t, _ in row["views"] if t.strip())
    locked = max((p for t, p in row["views"] if key(t) == old), default=0)
    nearby = peers(row, group)
    options = record["beam"]
    consensus = stem_consensus(original, options)
    for rank, (word, p) in enumerate(options, 1):
        new = key(word)
        if not new or new == old or not word.isascii():
            continue
        if word == link:
            yield word, "paired_fragments"
        if (
            rank <= 2
            and len(original) == 2
            and original[0].isalpha()
            and original[1] == "."
            and word == original[0]
            and p >= 0.30
            and votes[old] <= 2
            and nearby.get(new, 0) >= 2
        ):
            yield word, "repeated_initial"
        if not (word.isalpha() and original.isascii() and original.isalpha()):
            continue
        if new == consensus and p >= 0.50 and votes[old] <= 2:
            yield word, "stroke_consensus"
        if (
            rank <= 2
            and 2 <= len(old) <= 4
            and original.isupper()
            and word == original + original[-1]
            and votes[old] <= 3
            and p >= 0.60
            and record["contrast"][0] == word
        ):
            yield word, "repeated_stroke"
        if (
            len(old) == 2
            and len(new) == 3
            and original.isupper()
            and word.isupper()
            and new[::2] == old
            and votes[old] <= 3
            and rank <= 2
            and p >= 0.60
            and new in lang.vocab
            and lang.rank.get(new, math.inf) < 10000
            and max(nearby.get(new[1:], 0), nearby.get(new[:2], 0)) >= 3
        ):
            yield word, "overlapping_fragments"
        if (
            len(old) == 2
            and original.islower()
            and word.isupper()
            and len(word) == 2
            and new[0] == old[0]
            and p >= 0.30
            and any(v >= 3 for v in nearby.values())
            and sum(t == word for t, _ in recrops) >= 2
        ):
            x, y, r, s = row["box"]
            if max(r - x, s - y) < 16:
                yield word, "expanded_crop"
        if (
            len(old) >= 5
            and len(new) == len(old)
            and distance(old, new) == 1
            and rank <= 2
            and p >= 0.60
            and locked < 0.97
            and original.isupper() == word.isupper()
            and new in lang.vocab
            and not lang.known(old)
        ):
            possible = {
                key(t)
                for t, q in options
                if q >= 0.5
                and len(t) == len(old)
                and distance(key(t), old) == 1
                and key(t) in lang.vocab
            }
            if len(possible) == 1:
                yield word, "single_lexical_neighbor"
        if (
            rank > 4
            or p < 0.38
            or len(new) < 3
            or lang.rank.get(new, math.inf) >= 10000
            or not lang.known(new)
        ):
            continue
        if (
            original.istitle()
            and word.istitle()
            and len(old) >= 6
            and votes[old] <= 1
            and not lang.known(old)
            and p >= 0.60
            and rank <= 3
            and sum(len(t) == len(new) and distance(t, new) <= 2 for t in votes if t != old) >= 2
        ):
            yield word, "reader_cluster"
        if not (
            original.isupper()
            and word.isupper()
            and len(new) == len(old)
            and distance(old, new) == 1
        ):
            continue
        vowel = any(
            len(t) == len(old)
            and distance(t, new) == distance(t, old) == 1
            and all(c == w or c in "aeiou" for c, w in zip(t, new, strict=True))
            for t in votes
        )
        if lang.known(old) and not (vowel and votes[old] <= 2):
            continue
        for neighbor, n in nearby.items():
            if n >= 3 and len(neighbor) >= 3:
                score = lang.cosine(new, neighbor)
                if score > 0.28 and score - lang.cosine(old, neighbor) > 0.23:
                    yield word, "semantic_neighbor"
                    break


def select(rows, evidence, lang, recrops=None):
    """Return one selected string per ID. No scores or references are accepted as feedback."""
    rows = list(rows)
    if not rows or len(rows) != len(evidence) or {r["id"] for r in rows} != set(evidence):
        raise ValueError("Incomplete or duplicated evidence")
    groups = defaultdict(list)
    for r in rows:
        record = evidence[r["id"]]
        for candidate in [*r["views"], *record["beam"], record["contrast"], record["greedy"]]:
            t, p = candidate
            if not isinstance(t, str) or not math.isfinite(p) or not 0 <= p <= 1:
                raise ValueError("Invalid optical evidence")
        if len(record["beam"]) > 5:
            raise ValueError("Expected at most five paths")
        groups[r["source"]].append(r)
    results = {}
    for group in groups.values():
        links = joins(group, evidence, lang)
        for r in group:
            uid = r["id"]
            original = base(r)
            record = evidence[uid]
            beam = record["beam"]
            first, prob = (beam or [record["greedy"]])[0]
            support = sum(key(t) == key(original) and bool(t.strip()) for t, _ in r["views"])
            previous = (
                first
                if (first.strip() and key(first) != key(original) and prob >= 0.78 and support <= 1)
                else original
            )
            selected = previous
            why = ["prior_disagreement"] if previous != original else []
            if previous == original:
                admissible = defaultdict(list)
                for word, reason in reasons(
                    r, group, record, lang, links.get(uid), (recrops or {}).get(uid, [])
                ):
                    admissible[word].append(reason)
                if len(admissible) == 1:
                    selected, why = next(iter(admissible.items()))
                elif admissible:
                    why = ["conflict_keep"]
            rank = next((i for i, (t, _) in enumerate(beam, 1) if t == selected), None)
            # The incumbent can be absent from the five readings. Preserve it on abstention.
            results[uid] = dict(
                original=original, prior=previous, selected=selected, rank=rank, reasons=why
            )
    return results
