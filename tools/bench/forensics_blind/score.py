"""Compare a complete frozen trial to one reader arm, returning aggregate results."""

import argparse
import hashlib
import json
import re
import unicodedata
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from blake3 import blake3

LOCK = "03952d4c0509a01ecbe27824f10c38bc02671c4ac9e4af81ad48915a319fe90c"
REPEAT = ("repeat", "offset", "changed", "reordered")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def norm(s):
    return re.sub(r"[^a-z0-9]", "", unicodedata.normalize("NFKC", s).casefold())


def targets(doc):
    return {tuple(f["pos"]): f for p in doc["pages"] for f in p["amounts"]}


def expected_checks(doc):
    """Index actual participant sets, including row/column permutations."""
    source = targets(doc)
    repeated = {}
    if doc["case"] in REPEAT:
        for pos, amount in source.items():
            page, r, c = pos
            if page == 2:
                peer = 1, r, c
                changed = amount["decimal"] != source[peer]["decimal"]
                require(changed == amount["revised"], "Repeat key disagreement")
                repeated[frozenset((pos, peer))] = "conflict" if changed else "match"
    groups = defaultdict(list)
    for p, r, c in source:
        groups[(1 if doc["case"] == "continued" else p), c].append((p, r, c))
    sums = {}
    for (p, c), participants in groups.items():
        require(sorted(r for _, r, _ in participants) == list(range(6)), "Missing operand")
        delta = sum(
            Decimal(source[pos]["decimal"]) * (-1 if pos[1] == 5 else 1) for pos in participants
        )
        require(bool(delta) == (c in doc["pages"][p - 1]["failures"]), "Sum key disagreement")
        sums[frozenset(participants)] = "conflict" if delta else "match"
    return {"arithmetic": sums, "repeat": repeated}


def locate(doc, layout):
    """Resolve the complete set of words in each authored amount rectangle."""
    by_page = {p["number"]: p["words"] for p in layout["pages"]}
    require(len(by_page) == len(layout["pages"]) == len(doc["pages"]), "Unexpected pages")
    amount_words = {}
    for pos, f in targets(doc).items():
        left, top, right, bottom = f["box"]
        words = by_page[pos[0]]
        ids = []
        for i, w in enumerate(words):
            b = w["bbox"]
            if left <= b["x"] + b["w"] / 2 < right and top <= b["y"] + b["h"] / 2 < bottom:
                ids.append(i)
        if ids:
            address = pos[0], tuple(ids)
            require(address not in amount_words, "Two amounts share source words")
            amount_words[address] = pos
    return by_page, amount_words


def ownership(doc, layout, report):
    source = targets(doc)
    pages, physical = locate(doc, layout)
    located = defaultdict(list)
    facts = {}
    out = Counter(
        documents=1,
        pages=len(pages),
        targets=len(source),
        emitted=0,
        untraced=0,
        exact=0,
        negative_exact=0,
        missing=0,
        multiple=0,
        wrong_amount=0,
        wrong_owner=0,
        incomplete=0,
        exact_flattened=0,
        duplicate_extra=0,
        unsupported_source=0,
    )
    known_tables = set()
    for table in report["tables"]:
        name = table["id"]
        require(isinstance(name, str) and name not in known_tables, "Duplicate table")
        known_tables.add(name)
        p = table["page"]
        require(p in pages, "Unknown page")
        columns = table["columns"]
        for r, row in enumerate(table["rows"]):
            require(len(row["values"]) == len(columns) == len(row["word_ids"]), "Ragged evidence")
            for c, (value, ids) in enumerate(zip(row["values"], row["word_ids"], strict=True)):
                if value is None:
                    continue
                address = (name, r, c)
                require(isinstance(value, str) and Decimal(value).is_finite(), "Bad value")
                require(
                    all(type(i) is int and 0 <= i < len(pages[p]) for i in ids), "Bad reference"
                )
                out["emitted"] += 1
                slot = physical.get((p, tuple(sorted(ids))))
                facts[address] = slot
                if slot is None:
                    out["untraced"] += 1
                    continue
                indices = sorted(ids, key=lambda idx: pages[p][idx]["bbox"]["x"])
                raw = "".join(pages[p][i]["text"] for i in indices)
                located[slot].append((address, value, row["label"], columns[c], raw))
    exact = set()
    for pos, truth in source.items():
        entries = located[pos]
        if not entries:
            out["missing"] += 1
            continue
        if len(entries) > 1:
            out["multiple"] += 1
            out["duplicate_extra"] += len(entries) - 1
            continue
        _, value, label, path, raw = entries[0]
        label = norm(label or "")
        require(isinstance(path, list), "Path must be a list")
        path = [norm(level or "") for level in path]
        expected = list(map(norm, truth["path"]))
        stub = norm(truth["label"])
        if Decimal(value) != Decimal(truth["decimal"]):
            out["wrong_amount"] += 1
        elif raw != truth["printed"]:
            out["unsupported_source"] += 1
        else:
            out["exact_flattened"] += int(label == stub and "".join(path) == "".join(expected))
            if label == stub and path == expected:
                exact.add(pos)
                out["exact"] += 1
                out["negative_exact"] += int(Decimal(value) < 0)
            elif (not label or label == stub) and (
                path == expected
                or not any(path)
                or len([k for k in path if k]) < len(expected)
                and all(k in expected for k in path if k)
            ):
                out["incomplete"] += 1
            else:
                out["wrong_owner"] += 1
    require(
        out["emitted"]
        == out["targets"] - out["missing"] + out["duplicate_extra"] + out["untraced"],
        "Emission balance",
    )
    require(
        sum(
            out[k]
            for k in (
                "exact",
                "wrong_amount",
                "unsupported_source",
                "wrong_owner",
                "incomplete",
                "missing",
                "multiple",
            )
        )
        == len(source),
        "Target balance",
    )
    return out, facts, exact


def score_checks(doc, report, facts, exact):
    """Locate review evidence using source addresses, without matching by value."""
    oracle = expected_checks(doc)
    out = Counter()
    alerts = set()
    for kind, checks in oracle.items():
        seen = set()
        for status in ("match", "conflict"):
            out[kind + "_" + status + "_expected"] = list(checks.values()).count(status)
            for suffix in ("emitted", "supported", "exact", "unsupported", "reversed", "redundant"):
                out[kind + "_" + status + "_" + suffix] = 0
        for event in report.get("checks", []):
            rule = event["kind"]
            if not (rule == kind or (kind == "arithmetic" and rule.startswith("arithmetic_"))):
                continue
            status = event["status"]
            if status == "ambiguous":
                out[kind + "_ambiguous"] += 1
                continue
            require(status in ("match", "conflict"), "Invalid decision")
            prefix = kind + "_" + status + "_"
            out[prefix + "emitted"] += 1
            refs = list(map(tuple, event["cells"]))
            if status == "conflict":
                alerts.update(refs)
            cells = frozenset(facts.get(ref) for ref in refs)
            if len(cells) != len(refs) or cells not in checks:
                out[prefix + "unsupported"] += 1
            elif checks[cells] != status:
                out[prefix + "reversed"] += 1
            elif cells in seen:
                out[prefix + "redundant"] += 1
            else:
                seen.add(cells)
                out[prefix + "supported"] += 1
                out[prefix + "exact"] += int(cells.issubset(exact))
        for status in ("match", "conflict"):
            prefix = kind + "_" + status + "_"
            require(
                out[prefix + "emitted"]
                == sum(
                    out[prefix + k] for k in ("supported", "reversed", "unsupported", "redundant")
                ),
                "Check balance",
            )
            out[prefix + "missed"] = out[prefix + "expected"] - out[prefix + "supported"]
    out["conflict_cited_emissions"] = len(alerts.intersection(facts))
    out["unverified_emissions_outside_conflicts"] = sum(
        slot not in exact and ref not in alerts for ref, slot in facts.items()
    )
    return out


def audit(key, layout, report, receipt):
    digest = key["source_blake3"]
    require(receipt["status"] == "parsed", "Failed or reused parse")
    result = receipt["result"]
    require(result["attempts"] == 1 and result["source_blake3"] == digest, "Bad parse receipt")
    require(result["layout_blake3"] == blake3(layout).hexdigest(), "Bad layout digest")
    data = json.loads(layout)
    require(data["source_blake3"] == report["source_blake3"] == digest, "Mixed sources")
    summary, stats = data["summary"], data["document"]["stats"]
    require(
        not any(summary[k] for k in ("ocr_pages", "model_calls", "structure_pages")),
        "Expected ordinary native read",
    )
    require(
        stats["unassigned_words"] == stats["duplicated_words"] == 0
        and stats["chars_in"] == stats["chars_out"] + stats["hyphens_removed"],
        "Accounting",
    )
    return data


def score(root, layouts, reports):
    payload = (root / "key.json").read_bytes()
    require(sha(payload) == LOCK, "Trial key mismatch")
    key = json.loads(payload)
    for directory, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json")):
        require(
            {p.name for p in directory.glob("*" + suffix)} == {s + suffix for s in key},
            "Unexpected source set",
        )
    require({p.stem for p in reports.glob("*.json")} == set(key), "Unexpected report set")
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = list(map(json.loads, log.splitlines()))
    index = {r["name"]: r for r in receipts}
    require(len(index) == len(receipts) and set(index) == set(key), "Incomplete parse log")
    total, by_case, by_format = Counter(), defaultdict(Counter), defaultdict(Counter)
    manifest = {}
    for stem, doc in sorted(key.items()):
        require(
            doc["source_blake3"]
            == blake3((root / "pdfs" / (stem + ".pdf")).read_bytes()).hexdigest(),
            "Source changed",
        )
        layout = (layouts / (stem + ".layout.json")).read_bytes()
        encoded = (reports / (stem + ".json")).read_bytes()
        report = json.loads(encoded)
        manifest[stem] = (sha(layout), sha(encoded))
        data = audit(doc, layout, report, index[stem])
        counts, facts, exact = ownership(doc, data, report)
        counts.update(score_checks(doc, report, facts, exact))
        total.update(counts)
        by_case[doc["case"]].update(counts)
        by_format[doc["format"]].update(counts)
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
