"""Measure signed ownership, including sign errors with incomplete source references."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensics_blind.score import (  # noqa: E402
    audit,
    norm,
    ownership,
    require,
    sha,
    targets,
)

LOCK = "edde73c6149dbc488b1d9cddf076f5f725439b055b99a8365923ef3d190bbd0a"


def inside(words, box):
    left, top, right, bottom = box
    ids = set()
    for i, word in enumerate(words):
        b = word["bbox"]
        if left <= b["x"] + b["w"] / 2 < right and top <= b["y"] + b["h"] / 2 < bottom:
            ids.add(i)
    return ids


def polarity(doc, layout, report):
    out, _, exact = ownership(doc, layout, report)
    source = targets(doc)
    words = layout["pages"][0]["words"]
    amounts = {k: inside(words, t["box"]) for k, t in source.items()}
    digits = {i for i, w in enumerate(words) if any(c.isdigit() for c in w["text"])}
    cores = {}
    for k, ids in amounts.items():
        key = frozenset(ids & digits)
        if key:
            require(key not in cores, "Duplicate digit support")
            cores[key] = k
    missing = doc["pages"][0]["empty"]
    out["placeholders"] = len(missing)
    marks = {i for e in missing for i in inside(words, e["box"])}
    gaps = {(norm(e["label"]), tuple(map(norm, e["path"]))) for e in missing}
    out.update(placeholder_claims=0, with_placeholder_word=0, unlocated_numeric_claims=0)
    projected = defaultdict(list)
    for table in report["tables"]:
        for row in table["rows"]:
            for path, v, ids in zip(table["columns"], row["values"], row["word_ids"], strict=True):
                if v is None:
                    continue
                slot = (norm(row["label"] or ""), tuple(norm(s or "") for s in path))
                out["placeholder_claims"] += int(slot in gaps)
                out["with_placeholder_word"] += int(bool(marks.intersection(ids)))
                k = cores.get(frozenset(digits.intersection(ids)))
                if k is None:
                    out["unlocated_numeric_claims"] += 1
                else:
                    projected[k].append((Decimal(v), set(ids)))
    for sign in ("negative", "positive"):
        for key in (
            "targets",
            "strict_exact",
            "unclaimed",
            "multi",
            "wrong_polarity",
            "sign_flip_only",
            "not_exact",
            "invalid_evidence",
            "zero",
        ):
            out[sign + "_" + key] = 0
    for pos, truth in source.items():
        prefix = "negative_" if truth["negative"] else "positive_"
        expected = Decimal(truth["decimal"])
        claims = projected[pos]
        opposite = [v for v, _ in claims if v and v.is_signed() != expected.is_signed()]
        unique = pos in exact and len(claims) == 1
        out[prefix + "targets"] += 1
        out[prefix + "strict_exact"] += int(unique)
        out[prefix + "not_exact"] += int(not unique)
        out[prefix + "unclaimed"] += int(not claims)
        out[prefix + "multi"] += int(len(claims) > 1)
        out[prefix + "wrong_polarity"] += int(bool(opposite))
        out[prefix + "sign_flip_only"] += int(-expected in opposite)
        out[prefix + "invalid_evidence"] += int(any(ids != amounts[pos] for _, ids in claims))
        out[prefix + "zero"] += int(any(v == 0 for v, _ in claims))
    out["strict_exact"] = out["negative_strict_exact"] + out["positive_strict_exact"]
    out["wrong_polarity"] = out["negative_wrong_polarity"] + out["positive_wrong_polarity"]
    return out


def score(root, layouts, reports):
    payload = (root / "key.json").read_bytes()
    require(sha(payload) == LOCK, "Unexpected trial")
    key = json.loads(payload)
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {s + suffix for s in key},
            "Unexpected files",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    rows = list(map(json.loads, log.splitlines()))
    receipts = {r["name"]: r for r in rows}
    require(len(receipts) == len(rows) and set(receipts) == set(key), "Incomplete parse receipts")
    groups = {t: defaultdict(Counter) for t in ("case", "rule", "design")}
    pairs = defaultdict(Counter)
    total = Counter()
    manifest = {}
    for name, doc in sorted(key.items()):
        raw = (root / "pdfs" / (name + ".pdf")).read_bytes()
        require(blake3(raw).hexdigest() == doc["source_blake3"], "Changed input")
        layout = (layouts / (name + ".layout.json")).read_bytes()
        encoded = (reports / (name + ".json")).read_bytes()
        manifest[name] = (sha(layout), sha(encoded))
        report = json.loads(encoded)
        measured = audit(doc, layout, report, receipts[name])
        counts = polarity(doc, measured, report)
        total.update(counts)
        for field, group in groups.items():
            group[doc[field]].update(counts)
        pairs[doc["case"] + "_" + doc["rule"]].update(counts)
    return dict(
        total=total,
        by_case=groups["case"],
        by_rule=groups["rule"],
        by_design=groups["design"],
        by_pair=pairs,
        key_sha256=LOCK,
        results_sha256=sha(json.dumps(manifest, sort_keys=True).encode()),
        log_sha256=sha(log),
        scorer_sha256=sha(Path(__file__).read_bytes()),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("layouts", type=Path)
    parser.add_argument("reports", type=Path)
    args = parser.parse_args()
    print(json.dumps(score(args.root, args.layouts, args.reports), indent=2, sort_keys=True))
