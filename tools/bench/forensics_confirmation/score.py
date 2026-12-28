"""Evaluate a complete set of privately generated financial disclosures."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from itertools import combinations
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

LOCK = "2a8a2d7a0dfff57ae1ed937ad91fb0783e8210101d09647d871c828ccc797ea3"


def scoped_relations(doc):
    """Use the authored issuer, measurement basis, currency, label and full period path."""
    repeats = defaultdict(list)
    sums = defaultdict(list)
    source = targets(doc)
    for (p, r, c), a in source.items():
        page = doc["pages"][p - 1]
        scope = (page["issuer"], page["basis"], page["unit"])
        repeats[scope, a["label"], tuple(a["path"])].append((p, r, c))
        sums[p, c].append((p, r, c))
    result = {"repeat": {}, "arithmetic": {}}
    for slots in repeats.values():
        require(len(slots) <= 2, "More than two comparable disclosures")
        for a, b in combinations(slots, 2):
            changed = source[a]["decimal"] != source[b]["decimal"]
            require(changed == (source[a]["changed"] or source[b]["changed"]), "Bad comparison")
            result["repeat"][frozenset((a, b))] = "conflict" if changed else "match"
    for (p, c), slots in sums.items():
        totals = [s for s in slots if source[s]["label"] == "Total"]
        if not totals:
            require(c == 0, "Unexpected missing total")
            continue
        require(len(totals) == 1 and c != 0, "Duplicate total")
        delta = sum(Decimal(source[s]["decimal"]) * (-1 if s == totals[0] else 1) for s in slots)
        require(bool(delta) == (c in doc["pages"][p - 1]["broken"]), "Bad sum")
        result["arithmetic"][frozenset(slots)] = "conflict" if delta else "match"
    return result


def gaps(doc, report):
    """Detect amounts declared at an omitted key even if word references are missing."""
    slots = set()
    for p, page in enumerate(doc["pages"], 1):
        paths = {a["pos"][2]: tuple(map(norm, a["path"])) for a in page["amounts"]}
        labels = {a["pos"][1]: norm(a["label"]) for a in page["amounts"]}
        actual = {(a["pos"][1], a["pos"][2]) for a in page["amounts"]}
        for r, label in labels.items():
            for c, path in paths.items():
                if (r, c) not in actual:
                    slots.add((p, label, path))
    require(len(slots) == 2 * len(doc["pages"]), "Unexpected gap count")
    claims = Counter()
    for table in report["tables"]:
        for row in table["rows"]:
            for col, value in zip(table["columns"], row["values"], strict=True):
                key = (table["page"], norm(row["label"] or ""), tuple(norm(s or "") for s in col))
                if value is not None and key in slots:
                    claims[key] += 1
    return dict(
        omitted_slots=len(slots), omitted_claims=claims.total(), omitted_keys_claimed=len(claims)
    )


def decisions(doc, report, facts, exact):
    """A calibrated event needs exactly the intended members and the expected status."""
    out = Counter()
    oracle = scoped_relations(doc)
    alerts = set()
    for kind, expected in oracle.items():
        seen = set()
        for status in ("match", "conflict"):
            prefix = f"{kind}_{status}_"
            out[prefix + "expected"] = list(expected.values()).count(status)
            for k in ("emitted", "supported", "exact", "unsupported", "reversed", "redundant"):
                out[prefix + k] = 0
        for event in report.get("checks", []):
            rule = event["kind"]
            if not (rule == kind or (kind == "arithmetic" and rule.startswith("arithmetic_"))):
                continue
            status = event["status"]
            if status == "ambiguous":
                out[kind + "_ambiguous"] += 1
                continue
            require(status in ("match", "conflict"), "Unknown verdict")
            prefix = f"{kind}_{status}_"
            out[prefix + "emitted"] += 1
            refs = list(map(tuple, event["cells"]))
            if status == "conflict":
                alerts.update(refs)
            members = frozenset(facts.get(ref) for ref in refs)
            if len(members) != len(refs) or members not in expected:
                out[prefix + "unsupported"] += 1
                if kind == "repeat" and None not in members:
                    pages = {pos[0] for pos in members}
                    scopes = set()
                    for p in pages:
                        info = doc["pages"][p - 1]
                        scopes.add((info["issuer"], info["unit"], info["basis"]))
                    if len(scopes) > 1:
                        out[prefix + "cross_scope"] += 1
            elif expected[members] != status:
                out[prefix + "reversed"] += 1
            elif members in seen:
                out[prefix + "redundant"] += 1
            else:
                seen.add(members)
                out[prefix + "supported"] += 1
                out[prefix + "exact"] += int(members.issubset(exact))
        for status in ("match", "conflict"):
            prefix = f"{kind}_{status}_"
            require(
                out[prefix + "emitted"]
                == sum(
                    out[prefix + k] for k in ("supported", "unsupported", "reversed", "redundant")
                ),
                "Check balance",
            )
            out[prefix + "missed"] = out[prefix + "expected"] - out[prefix + "supported"]
    out["conflict_cited_emissions"] = len(alerts.intersection(facts))
    out["unverified_emissions_outside_conflicts"] = sum(
        slot not in exact and ref not in alerts for ref, slot in facts.items()
    )
    return out


def score(root, layouts, reports):
    payload = (root / "key.json").read_bytes()
    require(sha(payload) == LOCK, "Key changed")
    key = json.loads(payload)
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {f.name for f in folder.glob("*" + suffix)} == {stem + suffix for stem in key},
            "Unexpected file set",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = list(map(json.loads, log.splitlines()))
    index = {r["name"]: r for r in receipts}
    require(len(index) == len(receipts) and set(index) == set(key), "Unexpected parse records")
    total, by_case, by_format = Counter(), defaultdict(Counter), defaultdict(Counter)
    manifest = {}
    for stem, doc in sorted(key.items()):
        require(
            doc["source_blake3"]
            == blake3((root / "pdfs" / (stem + ".pdf")).read_bytes()).hexdigest(),
            "Changed PDF",
        )
        layout = (layouts / (stem + ".layout.json")).read_bytes()
        encoded = (reports / (stem + ".json")).read_bytes()
        manifest[stem] = (sha(layout), sha(encoded))
        report = json.loads(encoded)
        data = audit(doc, layout, report, index[stem])
        counts, facts, exact = ownership(doc, data, report)
        counts.update(gaps(doc, report))
        counts.update(decisions(doc, report, facts, exact))
        total.update(counts)
        by_case[doc["case"]].update(counts)
        by_format[doc["design"]].update(counts)
    return dict(
        key_sha256=LOCK,
        results_sha256=sha(json.dumps(manifest, sort_keys=True).encode()),
        scorer_sha256=sha(Path(__file__).read_bytes()),
        log_sha256=sha(log),
        total=total,
        by_case=by_case,
        by_format=by_format,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("layouts", type=Path)
    parser.add_argument("reports", type=Path)
    args = parser.parse_args()
    print(json.dumps(score(args.root, args.layouts, args.reports), sort_keys=True, indent=2))
