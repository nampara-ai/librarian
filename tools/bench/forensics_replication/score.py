"""Score projected one-page financial statements against Statistics Canada tables."""

import argparse
import json
import re
import sys
import unicodedata
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from canada import MANIFEST, fingerprint, sha

BENCH = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(BENCH), str(BENCH / "forensics_transfer")]
from forensics_transfer.score import require, verify  # noqa: E402


def fold(s):
    return re.sub("[^a-z0-9]", "", unicodedata.normalize("NFKD", s).casefold())


def stub(s):
    return re.sub(r"(?<=[a-z])1$", "", fold(s))


def path(s):
    s = re.sub(r"(?<=\d)\s*[rp](?![a-z])", "", s.casefold())
    return fold(s.replace("%", " percent "))


MEASURES = tuple(
    path(s) for s in ("millions of dollars", "% change", "median (2022 constant dollars)")
)


def terminal(s):
    for u in MEASURES:
        if s.endswith(u):
            return s[: -len(u)]
    return s


def emitted(report, width):
    seen = set()
    for t in report["tables"]:
        require(t["id"] not in seen and t["page"] == 1, "Bad table")
        seen.add(t["id"])
        require(all(isinstance(c, list) for c in t["columns"]), "Bad heading path")
        headings = [path(" ".join(c)) for c in t["columns"]]
        for r in t["rows"]:
            label = stub(r["label"])
            for v, heading, refs in zip(r["values"], headings, r["word_ids"], strict=True):
                if v is None:
                    continue
                require(isinstance(v, str) and Decimal(v).is_finite(), "Invalid number")
                require(
                    refs and all(type(i) is int and 0 <= i < width for i in refs), "Bad source link"
                )
                yield label, heading, Decimal(v), refs


def measure(doc, report, width, strict):
    cols = [
        path(h + " " + u) if strict else path(h)
        for h, u in zip(doc["periods"], doc["units"], strict=True)
    ]
    require(len(set(cols)) == len(cols) and all(cols), "Period key collision")
    labels = set()
    expected = {}
    signed, side, headed = Counter(), Counter(), Counter()
    absent = set()
    for label, vals in doc["rows"]:
        name = stub(label)
        require(name and name not in labels, "Publisher row collision")
        labels.add(name)
        for col, v in zip(cols, vals, strict=True):
            if v is None:
                absent.add((name, col))
                continue
            amount = Decimal(v)
            signed[amount] += 1
            side[name, amount] += 1
            headed[col, amount] += 1
            expected[name, col] = amount
    counts = Counter(
        pages=1,
        eligible=len(expected),
        exact=0,
        wrong=0,
        unassigned=0,
        multiple=0,
        multiple_emitted=0,
        sign_only=0,
        negative=0,
        negative_exact=0,
        zero=0,
        zero_exact=0,
        emitted=0,
        outside_keys=0,
        at_ellipsis=0,
        reused_words=0,
    )
    raw, obs_side, obs_head = Counter(), Counter(), Counter()
    found = defaultdict(list)
    used = set()
    for name, col, v, refs in emitted(report, width):
        counts["emitted"] += 1
        counts["reused_words"] += len(refs) - len(set(refs) - used)
        used.update(refs)
        if not strict:
            col = terminal(col)
        raw[v] += 1
        obs_side[name, v] += 1
        obs_head[col, v] += 1
        k = name, col
        if k in expected:
            found[k].append(v)
        elif k in absent:
            counts["at_ellipsis"] += 1
        else:
            counts["outside_keys"] += 1
    counts["amount_matches"] = (signed & raw).total()
    counts["stub_amount_matches"] = (side & obs_side).total()
    counts["heading_amount_matches"] = (headed & obs_head).total()
    outcomes = {}
    for k, amount in expected.items():
        vals = found[k]
        if not vals:
            kind = "unassigned"
        elif len(vals) > 1:
            kind = "multiple"
            counts["multiple_emitted"] += len(vals)
        elif vals[0] != amount:
            kind = "wrong"
            counts["sign_only"] += int(vals[0] == -amount)
        else:
            kind = "exact"
        counts[kind] += 1
        outcomes[k] = kind
        if amount <= 0:
            attr = "negative" if amount < 0 else "zero"
            counts[attr] += 1
            counts[attr + "_exact"] += int(kind == "exact")
    require(
        sum(counts[k] for k in ("exact", "wrong", "multiple", "unassigned")) == len(expected),
        "Target accounting failed",
    )
    require(
        sum(
            counts[k] for k in ("exact", "wrong", "multiple_emitted", "at_ellipsis", "outside_keys")
        )
        == counts["emitted"],
        "Emission accounting failed",
    )
    return counts, outcomes


def evaluate(root, key, layouts, reports):
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        require(
            {p.name for p in folder.glob("*" + suffix)} == {s + suffix for s in key},
            "Unexpected files",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = [json.loads(s) for s in log.splitlines()]
    index = {r["name"]: r for r in receipts}
    require(len(index) == len(receipts) and index.keys() == key.keys(), "Incomplete parse log")
    files = {}
    totals, groups, states = (
        defaultdict(Counter),
        defaultdict(lambda: defaultdict(Counter)),
        defaultdict(dict),
    )
    for stem, doc in sorted(key.items()):
        raw = (layouts / (stem + ".layout.json")).read_bytes()
        payload = (reports / (stem + ".json")).read_bytes()
        files[stem] = sha(raw), sha(payload)
        report = json.loads(payload)
        width = verify(stem, root / "pdfs", doc, raw, report, index[stem])
        require(report["layout_blake3"] == index[stem]["result"]["layout_blake3"], "Wrong report")
        for name, strict in [("full_path", True), ("period_path", False)]:
            counts, status = measure(doc, report, width, strict)
            totals[name].update(counts)
            groups[name][doc["family"]].update(counts)
            states[name].update({(stem, *k): v for k, v in status.items()})
    return dict(
        total=totals,
        by_family=groups,
        artifacts_sha256=fingerprint(files),
        parse_log_sha256=sha(log),
    ), states


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument(
        "--arm", nargs=3, metavar=("NAME", "LAYOUTS", "REPORTS"), action="append", required=True
    )
    a = p.parse_args()
    key = json.loads((a.root / "truth.json").read_bytes())
    digest = fingerprint(key)
    require(digest == json.loads(MANIFEST.read_bytes())["answers"], "Invalid key")
    arms, paired = {}, {}
    initial = None
    for name, layout, out in a.arm:
        require(name not in arms, "Duplicate arm")
        arms[name], current = evaluate(a.root, key, Path(layout), Path(out))
        if initial is None:
            first, initial = name, current
            continue
        paired[name] = {}
        for kind, states in initial.items():
            require(current[kind].keys() == states.keys(), "Different targets")
            paired[name][kind] = Counter(f"{v}_to_{current[kind][k]}" for k, v in states.items())
    result = dict(
        truth_sha256=digest,
        reference=first,
        arms=arms,
        paired=paired,
        scorer_sha256=sha(Path(__file__).read_bytes()),
        preparer_sha256=sha(Path(__file__).with_name("canada.py").read_bytes()),
    )
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
