"""Score a completed development replay against three baselines. Keep transfer splits closed."""

import argparse
import json
from pathlib import Path
from zipfile import ZipFile

if __package__:
    from .pilot_audit import check, compare, edit, norm, sha
    from .run import development, load, read_colab, write
else:
    from pilot_audit import check, compare, edit, norm, sha
    from run import development, load, read_colab, write


def audit(rows, evidence, decisions, pairs, gold):
    ids = {r["id"] for r in rows}
    check(
        len(rows) == len(pairs) == len(ids)
        and ids == set(gold) == set(decisions) == set(evidence) == {p["id"] for p in pairs},
        "Incorrect membership",
    )
    notebook = {p["id"]: p["selected"] for p in pairs}
    six = {}
    prior = {}
    hard, available = set(), set()
    for r in rows:
        uid = r["id"]
        original = r["views"][r["chosen"]][0] if r["chosen"] is not None else ""
        six[uid] = original
        record = evidence[uid]
        paths = record["beam"]
        new, score = (paths or [record["greedy"]])[0]
        support = sum(bool(t.strip()) and norm(t) == norm(original) for t, _ in r["views"])
        prior[uid] = (
            new
            if new.strip() and norm(new) != norm(original) and score >= 0.78 and support <= 1
            else original
        )
        d = decisions[uid]
        check(d["original"] == original and d["prior"] == prior[uid], "Inconsistent prior")
        check(
            d["selected"] == prior[uid]
            or (prior[uid] == original and d["selected"] in {t for t, _ in paths}),
            "Unobserved selection",
        )
        if all(norm(t) != norm(gold[uid]) for t, _ in r["views"]):
            hard.add(uid)
            if any(norm(t) == norm(gold[uid]) for t, _ in paths):
                available.add(uid)
    for p in pairs:
        check(
            gold[p["id"]] == p["reference"] and p["baseline"] == six[p["id"]],
            "Inconsistent Colab reference or baseline",
        )
    selected = {k: v["selected"] for k, v in decisions.items()}

    def score(pred):
        hit = {u for u in ids if norm(pred[u]) == norm(gold[u])}
        return dict(
            folded=len(hit),
            literal=sum(pred[u] == gold[u] for u in ids),
            hard_hits=len(hit & hard),
            available_hits=len(hit & available),
            folded_edits=sum(edit(norm(pred[u]), norm(gold[u])) for u in ids),
            literal_edits=sum(edit(pred[u], gold[u]) for u in ids),
        )

    bases = dict(six_view=six, disagreement=prior, notebook=notebook)
    checks = {name: compare(selected, prev, gold) for name, prev in bases.items()}
    return dict(
        n=len(ids),
        hard=len(hard),
        available=len(available),
        scores={k: score(v) for k, v in dict(**bases, selected=selected).items()},
        comparisons=checks,
        regression_free=all(c["regression_free"] for c in checks.values()),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", type=Path)
    parser.add_argument("colab", type=Path)
    parser.add_argument("replay", type=Path)
    args = parser.parse_args()
    rows = development(args.inputs)
    meta = load((args.replay / "run.json").read_bytes())
    check(sha(args.colab.read_bytes()) == meta["observations"], "Different Colab archive")
    check(
        sha(Path(__file__).with_name("ranker.py").read_bytes()) == meta["ranker"],
        "Different selector version",
    )
    evidence, epoch = read_colab(args.colab, rows, meta["epoch"])
    raw = (args.replay / "selected.json").read_bytes()
    decisions = load((args.replay / "decisions.json").read_bytes())
    check(
        load(raw) == {k: v["selected"] for k, v in decisions.items()}, "Inconsistent replay files"
    )
    with ZipFile(args.colab) as z:
        pairs = z.read("development-pairs.json")
        expected = f"{sha(pairs)}  development-pairs.json"
        check(expected in z.read("SHA256SUMS").decode().splitlines(), "Incorrect pairs checksum")
    with ZipFile(args.inputs) as z:
        gold = load(z.read("dev-labels.json"))
    report = audit(rows, evidence, decisions, load(pairs), gold)
    check(report["n"] == 900 and report["hard"] == 122, "Unexpected cohort")
    report.update(epoch=epoch, prediction_sha256=sha(raw))
    write(args.replay / "development-audit.json", report)
    print(json.dumps(report, indent=2))
    if not report["regression_free"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
