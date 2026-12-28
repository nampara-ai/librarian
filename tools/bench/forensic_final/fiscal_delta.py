"""Compare exact ownership sets and diagnose missing-key evidence after scoring."""

import json
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from score import score as sc

ARMS = ("guarded", "peer", "bridge")


def numbers(doc, words):
    """Map each eligible account and year to its local printed digit words."""
    hits = Counter(sc.norm(r["label"]) for r in doc["rows"])
    locations = {}
    for r in doc["rows"]:
        label = sc.norm(r["label"])
        if hits[label] != 1:
            continue
        for year, v, (x, y, x1, y1) in zip(doc["years"], r["values"], r["boxes"], strict=True):
            if v is None:
                continue
            ids = []
            for i, w in enumerate(words):
                b = w["bbox"]
                if (
                    x <= b["x"] + b["w"] / 2 <= x1
                    and y <= b["y"] + b["h"] / 2 <= y1
                    and any(c.isdigit() for c in w["text"])
                ):
                    ids.append(i)
            sc.require(ids, "No digit provenance")
            locations[label, year] = (set(ids), Decimal(v))
    return locations


def trace(raw, years):
    """Index the actual, held and withheld evidence separately."""
    records = defaultdict(list)
    for group in ("tables", "withheld"):
        for t in raw.get(group, []):
            for row in t["rows"]:
                for path, v, ids in zip(t["columns"], row["values"], row["word_ids"], strict=True):
                    if v is None:
                        continue
                    for i in ids:
                        records[i].append(
                            (
                                group,
                                sc.norm(row["label"]),
                                sc.year(path, years),
                                Decimal(v),
                            )
                        )
            for ids in t.get("held_word_ids", []):
                for i in ids:
                    records[i].append(("held", None, None, None))
    return records


def reason(ids, value, key, claims, raw):
    assignments = {a for i in ids for a in claims.get(i, ())}
    active = [x for x in assignments if x[0] == "tables"]
    if len(active) > 1:
        return "multiple_owners"
    if active:
        _, stub, period, decimal = active[0]
        if decimal != value:
            return "amount"
        if period != key[1]:
            return "year"
        if stub != key[0]:
            if stub.startswith(key[0]):
                return "stub_extended"
            if key[0].endswith(stub):
                return "stub_missing_prefix"
            return "stub_other"
        return "duplicate_key"
    if any(t[0] == "withheld" for t in assignments):
        return "withheld_table"
    if assignments:
        return "held_word"
    if raw.get("withheld") and not raw["tables"]:
        return "withheld_page_unmapped"
    return "no_digit_claim"


def main(root, layouts, run):
    key = json.loads((root / "truth.json").read_bytes())
    locked = json.loads(sc.MANIFEST.read_bytes())["lock"]
    sc.require(sc.fingerprint(key) == locked, "Unexpected answer key")
    paired = (run / "paired.json").read_bytes()
    saved = json.loads(paired)
    sc.require(
        saved["truth_sha256"] == locked
        and saved["scorer_sha256"] == sc.sha(Path(sc.__file__).read_bytes()),
        "Wrong study",
    )
    states = {}
    for arm in ARMS:
        result, states[arm] = sc.evaluate(root, key, layouts, run / arm)
        sc.require(result == saved["arms"][arm], "Result or original artifacts changed")
    sc.require(
        all(s.keys() == states["guarded"].keys() for s in states.values()),
        "Mismatched target inventory",
    )
    overall = Counter()
    by_page = {}
    for name, doc in sorted(key.items()):
        words = json.loads((layouts / (name + ".layout.json")).read_bytes())["pages"][0]["words"]
        raw = {a: json.loads((run / a / (name + ".json")).read_bytes()) for a in ARMS}
        evidence = {a: trace(raw[a], doc["years"]) for a in ARMS}
        counts = Counter(
            eligible=0,
            both=0,
            peer_only=0,
            bridge_only=0,
            neither=0,
            guarded_retained=0,
            guarded_lost=0,
            bridge_added=0,
            guarded_lost_by_peer=0,
        )
        for cell, (ids, v) in numbers(doc, words).items():
            g, p, b = (states[a][name, *cell] == "exact" for a in ARMS)
            counts["eligible"] += 1
            bucket = ("both" if b else "peer_only") if p else ("bridge_only" if b else "neither")
            counts[bucket] += 1
            if v < 0:
                counts[bucket + "_negative"] += 1
            counts["guarded_retained"] += int(g and b)
            counts["guarded_lost"] += int(g and not b)
            counts["guarded_lost_by_peer"] += int(g and not p)
            counts["bridge_added"] += int(b and not g)
            for arm, good in (("peer", p), ("bridge", b)):
                if not good:
                    why = reason(ids, v, cell, evidence[arm], raw[arm])
                    counts[arm + "_miss_" + why] += 1
        sc.require(
            counts["eligible"] == saved["arms"]["peer"]["by_page"][name]["eligible"],
            "Missed targets",
        )
        by_page[name] = counts
        overall.update(counts)
    print(
        json.dumps(
            {
                "total": overall,
                "by_page": by_page,
                "truth_sha256": locked,
                "paired_sha256": sc.sha(paired),
                "script_sha256": sc.sha(Path(__file__).read_bytes()),
            },
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
