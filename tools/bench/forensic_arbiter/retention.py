"""Compare signed source assertions and scope changes independently of labels."""

import argparse
import hashlib
import json
from collections import Counter
from pathlib import Path


def signature(report):
    claims = Counter()
    scopes = Counter()
    for t in report["tables"]:
        for row in t["rows"]:
            for path, value, ids, unit in zip(
                t["columns"], row["values"], row["word_ids"], row["formats"], strict=True
            ):
                if value is None:
                    continue
                if not ids:
                    raise ValueError("Orphan amount")
                fact = (t["page"], row["label"], tuple(path), value, unit, tuple(ids))
                claims[fact] += 1
                scopes[(fact, row.get("prefix", ""), t["title"], t["unit"])] += 1
    return claims, scopes


def evaluate(path):
    stats = json.loads(path.with_suffix(".json").read_text())
    arms = ("finance", "decision")
    names = {f.name for f in (path / arms[0]).glob("*.json")}
    if not names or names != {f.name for f in (path / arms[1]).glob("*.json")}:
        raise ValueError("Incomplete run")
    digest = {arm: hashlib.sha256() for arm in arms}
    counts = Counter()
    for name in sorted(names):
        records = []
        for arm in arms:
            data = (path / arm / name).read_bytes()
            digest[arm].update(hashlib.sha256(data).digest())
            records.append(json.loads(data))
        if any(records[0][k] != records[1][k] for k in ("source_blake3", "layout_blake3")):
            raise ValueError("Mismatched native sources")
        (prior, scope), (current, newscope) = map(signature, records)

        def digits(facts):
            return Counter((f[0], f[3], f[4], f[5]) for f in facts.elements())

        old_digits = digits(prior)
        new_digits = digits(current)
        counts.update(
            retained_signed_source=(old_digits & new_digits).total(),
            lost_signed_source=(old_digits - new_digits).total(),
            new_signed_source=(new_digits - old_digits).total(),
            retained_with_changed_owner=(old_digits & new_digits).total()
            - (prior & current).total(),
            documents=1,
            prior=prior.total(),
            current=current.total(),
            retained=(prior & current).total(),
            added=(current - prior).total(),
            lost=(prior - current).total(),
            changed_scope_of_retained=(prior & current).total() - (scope & newscope).total(),
            documents_with_loss=int(bool(prior - current)),
            documents_with_additions=int(bool(current - prior)),
        )
    if any(digest[a].hexdigest() != stats["outputs"][a] for a in arms):
        raise ValueError("Unverified output set")
    return counts


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("run", nargs="+", type=Path)
    paths = ap.parse_args().run
    if len({p.name for p in paths}) != len(paths):
        raise ValueError("Duplicate study name")
    print(json.dumps({p.name: evaluate(p) for p in paths}, sort_keys=True, indent=2))
