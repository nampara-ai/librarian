"""Replay Kepler's unchanged audit-digits on the published partial-map trial.

The locked exchange is a bijection in every table. Inside an authored cell
each observed ASCII digit therefore has exactly one intended glyph value.
Check all occurrences by multiplicity, requiring distinct source indices and
coordinates. A proposed character contributes evidence only for its own
occurrence. No findings are propagated, and no PDF or record is modified.
"""

import argparse
import hashlib
import json
import subprocess
import tempfile
import time
from bisect import bisect_right
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3
from partial import IDENTITY, LOCK


def digest(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def measure(d, audit):
    (p,) = audit["pages"]
    if p["page"] != 1 or p["flagged"] != len(audit["findings"]):
        raise ValueError("Inconsistent coverage")
    out = Counter(pages=1, skipped=int(p["skipped"] is not None))
    out.update({k: p[k] for k in ("native_digits", "sampled", "decisive", "flagged")})
    inv = dict(zip(d["digits"], IDENTITY, strict=True))
    if sorted(inv) != list(IDENTITY):
        raise ValueError("Noninvertible intervention")
    seen, coords = set(), set()
    hits = defaultdict(list)
    for f in audit["findings"]:
        pos = f["x"], f["y"]
        if f["page"] != 1 or f["index"] in seen or pos in coords:
            raise ValueError("Duplicate or ambiguous finding")
        seen.add(f["index"])
        coords.add(pos)
        r = bisect_right(d["y"], f["y"]) - 1
        j = bisect_right(d["x"], f["x"]) - 1
        hits[r, j].append((f["original"], f["proposed"]))
    trans = str.maketrans(IDENTITY, d["digits"])
    for r, row in enumerate(d["grid"][1:], 1):
        for j, amount in enumerate(row[1:], 1):
            raw = amount.translate(trans)
            available = Counter(x for x in raw if x in inv)
            out["printed_digits"] += available.total()
            wrong = sum(a != b for a, b in zip(raw, amount, strict=True))
            right, alarm, bad = 0, 0, 0
            for old, guess in hits.pop((r, j), []):
                if available[old] <= 0:
                    raise ValueError("Incompatible finding inside authored amount")
                available[old] -= 1
                if old == inv[old]:
                    alarm += 1
                elif guess == inv[old]:
                    right += 1
                else:
                    bad += 1
            out.update(
                amounts=1,
                affected=int(wrong > 0),
                any_correct_support=int(right > 0),
                all_errors_supported=int(wrong > 0 and right == wrong and not alarm),
                wrong_digits=wrong,
                correct_suggestions=right,
                incorrect_suggestions_on_bad_digits=bad,
                good_digits_flagged=alarm,
                clean_amounts_flagged=int(not wrong and alarm > 0),
                missed_bad_digits=wrong - right - bad,
            )
    out["outside_amounts"] += sum(map(len, hits.values()))
    return out


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    cli.add_argument("librarian", type=Path)
    cli.add_argument("pdfium", type=Path)
    a = cli.parse_args()
    key = a.root / "key.json"
    if digest(key) != LOCK:
        raise ValueError("Unexpected key")
    data = json.loads(key.read_bytes())
    totals = defaultdict(Counter)
    by_face = defaultdict(Counter)
    errors = defaultdict(Counter)
    with tempfile.TemporaryDirectory() as library:
        elapsed = time.perf_counter()
        for name, d in sorted(data.items()):
            source = a.root / "pdfs" / (name + ".pdf")
            if blake3(source.read_bytes()).hexdigest() != d["source"]:
                raise ValueError("Unexpected source")
            command = [
                a.librarian.resolve(),
                "--library",
                library,
                "audit-digits",
                source,
                "--pdfium",
                a.pdfium,
            ]
            audit = json.loads(subprocess.check_output(command, timeout=60))
            stats = measure(d, audit)
            totals[d["variant"]].update(stats)
            by_face[d["face"]].update(stats)
            for f in audit["findings"]:
                old, suggestion = f["original"], f["proposed"]
                if d["digits"][int(old)] == old:
                    errors[d["face"]][old + " to " + suggestion] += 1
        elapsed = time.perf_counter() - elapsed
    result = dict(
        binary_sha256=digest(a.librarian),
        pdfium_sha256=digest(a.pdfium),
        key_sha256=LOCK,
        script_sha256=digest(Path(__file__)),
        results=totals,
        totals_by_face=by_face,
        false_alarms_by_face=errors,
        elapsed_seconds_including_processes=elapsed,
    )
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
