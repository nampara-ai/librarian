"""Count paired fiscal ownership and physical disagreements from fixed scorer receipts.

A disagreement compares emitted claims sharing the identical set of source
digit IDs on one page. A claim can be physically correct and belong to a
different normalized account or period. Key transitions count each unique
eligible owner once, including abstentions. No predictions are modified.
"""

import argparse
import json
import sys
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

ARMS = ("finance", "native", "decision")
STUDIES = {k: "forensic_" + k for k in ("final", "review", "issuers", "future")}
STUDIES.update(
    fiscal="arb_fiscal",
    hard="arb_hard",
    repeat="arb_repeat",
    close="arb_close",
    locked="arb_locked",
)


def scorer(study):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    import forensic_issuers

    bench = Path(next(iter(forensic_issuers.__path__))).parent
    src = bench / STUDIES[study]
    sys.path.insert(0, str(src))
    from forensic_issuers import score

    score.require(score.MANIFEST.resolve() == (src / "inputs.json").resolve(), "Wrong study module")
    return score


def targets(sc, key):
    values = {}
    for name, doc in key.items():
        labels = Counter(sc.norm(r["label"]) for r in doc["rows"])
        for row in doc["rows"]:
            label = sc.norm(row["label"])
            if labels[label] != 1:
                continue
            for year, v in zip(doc["years"], row["values"], strict=True):
                if v is not None:
                    values[name, label, year] = Decimal(v)
    return values


def claims(sc, doc, words, report):
    cores = defaultdict(list)
    for t in report["tables"]:
        for r in t["rows"]:
            for value, ids, col in zip(r["values"], r["word_ids"], t["columns"], strict=True):
                if value is None:
                    continue
                digits = frozenset(i for i in ids if any(c.isdigit() for c in words[i]["text"]))
                if digits:
                    cores[digits].append(
                        (sc.norm(r["label"]), sc.year(col, doc["years"]), Decimal(value))
                    )
    return cores


def conflicts(index):
    out = Counter()
    left, right, chosen = (index[a] for a in ARMS)
    for digits in left.keys() | right.keys() | chosen.keys():
        if any(len(m.get(digits, ())) > 1 for m in index.values()):
            out["multiple_claims"] += 1
            continue
        if digits not in left or digits not in right:
            out[
                "finance_only"
                if digits in left
                else "native_only"
                if digits in right
                else "decision_only"
            ] += 1
            continue
        a, b = left[digits][0], right[digits][0]
        if a == b:
            out["same"] += 1
            continue
        out["disagree"] += 1
        out["account"] += int(a[0] != b[0])
        out["period"] += int(a[1] != b[1])
        out["value"] += int(a[2] != b[2])
        out["polarity"] += int(a[2] * b[2] < 0)
        if digits not in chosen:
            out["decision_absent"] += 1
        else:
            pick = chosen[digits][0]
            out[
                "picked_finance" if pick == a else "picked_native" if pick == b else "picked_other"
            ] += 1
    return out


def paired(scope, hits):
    f, n, d = (scope & hits[k] for k in ARMS)
    return dict(
        eligible=len(scope),
        finance=len(f),
        native=len(n),
        decision=len(d),
        both=len(f & n),
        finance_only=len(f - n),
        native_only=len(n - f),
        neither=len(scope - (f | n)),
        decision_from_both=len(f & n & d),
        decision_from_finance_only=len((f - n) & d),
        decision_from_native_only=len((n - f) & d),
        decision_from_neither=len(d - (n | f)),
        finance_retained=len(f & d),
        finance_gained=len(d - f),
        finance_lost=len(f - d),
        native_retained=len(n & d),
        native_gained=len(d - n),
        native_lost=len(n - d),
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("study", choices=sorted(STUDIES))
    for name in ("root", "layouts", "run"):
        p.add_argument(name, type=Path)
    a = p.parse_args()
    sc = scorer(a.study)
    key = json.loads((a.root / "truth.json").read_bytes())
    lock = json.loads(sc.MANIFEST.read_bytes())["lock"]
    raw = (a.run / "paired.json").read_bytes()
    receipt = json.loads(raw)
    sc.require(sc.fingerprint(key) == lock == receipt["truth_sha256"], "Changed answers")
    sc.require(receipt["scorer_sha256"] == sc.sha(Path(sc.__file__).read_bytes()), "Changed scorer")
    scope = targets(sc, key)
    negative = {k for k, v in scope.items() if v < 0}
    hits = {}
    states = {}
    physical = {}
    for arm in ARMS:
        report, s = sc.evaluate(a.root, key, a.layouts, a.run / arm)
        sc.require(report == receipt["arms"][arm], "Changed projection or receipt")
        sc.require(scope.keys() == s.keys(), "Eligibility mismatch")
        states[arm] = s
        hits[arm] = {k for k, v in s.items() if v == "exact"}
        t = report["total"]
        sc.require(
            len(hits[arm]) == t["exact"] and len(hits[arm] & negative) == t["negative_exact"],
            "Incorrect counts",
        )
        physical[arm] = {
            k: v
            for k, v in t.items()
            if k.startswith("physical_")
            or k
            in (
                "wrong",
                "multiple",
                "unassigned",
                "outside",
                "at_dash",
                "missing_reference",
                "reused_reference",
                "exact_supported",
                "emitted",
            )
        }
    for arm in set(ARMS) - {receipt["reference"]}:
        trans = Counter(states[receipt["reference"]][k] + "_to_" + states[arm][k] for k in scope)
        sc.require(trans == receipt["paired"][arm], "Transition mismatch")
    summary = {
        "total": paired(scope.keys(), hits),
        "negative": paired(negative, hits),
        "physical": physical,
        "digit_cores": Counter(),
        "by_page": {},
        "truth_sha256": lock,
        "paired_sha256": sc.sha(raw),
        "script_sha256": sc.sha(Path(__file__).read_bytes()),
    }
    for name, doc in sorted(key.items()):
        words = json.loads((a.layouts / (name + ".layout.json")).read_bytes())["pages"][0]["words"]
        index = {
            arm: claims(sc, doc, words, json.loads((a.run / arm / (name + ".json")).read_bytes()))
            for arm in ARMS
        }
        delta = conflicts(index)
        summary["digit_cores"].update(delta)
        pageset = {k for k in scope if k[0] == name}
        summary["by_page"][name] = dict(
            total=paired(pageset, hits),
            negative=paired(pageset & negative, hits),
            digit_cores=delta,
        )
    print(json.dumps(summary, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
