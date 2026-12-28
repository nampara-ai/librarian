"""Reconcile the frozen comparisons without access to any publisher PDF."""

import hashlib
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPORT = HERE.parents[2] / "review/records/arbitration"
HISTORY = ("initial", "second", "third", "final")
ISSUERS = {"fiscal": "initial", "hard": "initial", "repeat": "second", "close": "third"}
FEDERAL = {"economic": "initial", "quarterly": "second", "beyond": "third", "temporal": "final"}


def read(p):
    return json.loads(p.read_bytes())


def require(ok, note):
    if not ok:
        raise ValueError(note)


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def verify_confirmation(inputs, executables):
    for name in ("locked", "lockedgov"):
        panel = read(REPORT / "results/confirmation" / (name + ".json"))
        path = HERE.parent / ("arb_" + name)
        for binary in ("records", "parser", "pdfium"):
            require(panel["executable"][binary] == executables[binary], name + " " + binary)
        require(panel["executable"]["scorer"] == sha(path / "score.py"), name + " scoring")
        run, audit = panel["run"], panel["audit"]
        require(run["inputs"] == inputs and audit["script"] == sha(HERE / "certify.py"), name)
        require(audit["prior"] == run["outputs"]["decision"], name + " certification")
        if name == "locked":
            require(
                panel["receipts_sha256"]["paired.json"] == panel["transitions"]["paired_sha256"],
                name + " paired",
            )
            truth = read(path / "inputs.json")["lock"]
            scoring = HERE.parent / "forensic_issuers" / "score.py"
            amount, exact = "eligible", "exact_supported"
        else:
            truth = read(path / "sources.json")["answers"]
            require(read(path / "recurrence.json")["current"] == truth, name + " recurrence")
            scoring = path / "score.py"
            amount, exact = "targets", "strict_exact"
        initial = panel["scores"]
        checked = panel["checked_scores"]
        for grade in (initial, checked):
            require(
                grade["truth_sha256"] == truth and grade["scorer_sha256"] == sha(scoring),
                name + " scorer",
            )
        require(initial["arms"]["decision"] == checked["arms"]["decision"], name + " decision")
        if audit["prior"] == audit["checked"]:
            require(checked["arms"]["decision"] == checked["arms"]["checked"], name + " unchanged")
        grade = checked["arms"]["checked"]["total"]
        require(
            grade["pages"] == audit["stats"]["documents"] == run["totals"]["decision"]["documents"],
            name + " pages",
        )
        require(
            grade[exact] + grade["unassigned"] == grade[amount]
            and grade["negative_exact"] <= grade["negative"] <= grade[amount],
            name + " arithmetic",
        )
        require(grade["emitted"] == grade[exact] + grade["outside"], name + " output")
        if name == "locked":
            for arm in ("native", "finance", "decision"):
                require(
                    panel["transitions"]["total"][arm] == initial["arms"][arm]["total"][exact],
                    name + " transitions",
                )
        else:
            for key in (amount, exact, "negative", "negative_exact", "outside"):
                require(
                    sum(row[key] for row in checked["arms"]["checked"]["by_date"].values())
                    == grade[key],
                    name + " vintages",
                )
        print(
            name,
            {arm: s["total"][exact] for arm, s in initial["arms"].items()},
            "checked",
            grade[exact],
            "of",
            grade[amount],
            "negative",
            grade["negative_exact"],
            "outside",
            grade["outside"],
        )


def verify():
    releases = {
        phase: {p.stem: read(p) for p in (REPORT / "results" / phase).glob("*.json")}
        for phase in HISTORY
    }
    require([len(r) for r in releases.values()] == [22, 25, 28, 29], "Incomplete panels")
    tip = releases["final"]
    inputs = tip["temporal"]["run"]["inputs"]
    for filename, digest in inputs.items():
        if filename == "records":
            require(read(REPORT / "REPEAT.json")["executable"]["records"] == digest, filename)
            continue
        paths = [
            d / filename
            for d in [HERE, HERE.parent / "forensic_bridge", HERE.parent / "forensics"]
            if (d / filename).is_file()
        ]
        require(len(paths) == 1 and sha(paths[0]) == digest, filename)
    for name, entry in tip.items():
        run = entry["run"]
        require(
            run["inputs"] == inputs and run["outputs"]["decision"] == entry["audit"]["prior"], name
        )
        require(entry["audit"]["script"] == sha(HERE / "certify.py"), name)
        require(
            entry["audit"]["stats"]["documents"] == run["totals"]["decision"]["documents"], name
        )
        if "checked_scores" not in entry:
            require(
                entry["audit"]["checked"] == entry["audit"]["prior"],
                name + " differs without independent rescoring",
            )
        else:
            require(
                entry["scores"]["truth_sha256"] == entry["checked_scores"]["truth_sha256"], name
            )
        for phase in HISTORY:
            if name not in releases[phase]:
                continue
            previous = releases[phase][name]
            require(previous["run"]["layout_set"] == run["layout_set"], name + " layout")
            for arm in ["finance", "native"]:
                require(previous["run"]["outputs"][arm] == run["outputs"][arm], name + " baseline")
    for family in [ISSUERS, FEDERAL]:
        total = Counter()
        for name, stage in family.items():
            first = releases[stage][name]["scores"]
            end = tip[name]
            scores = end.get("checked_scores", end["scores"])
            require(
                first["truth_sha256"] == scores["truth_sha256"]
                and first["scorer_sha256"] == scores["scorer_sha256"],
                name,
            )
            arm = "checked" if "checked_scores" in end else "decision"
            d = scores["arms"][arm]["total"]
            target = d.get("eligible", d.get("targets"))
            strict = d.get("strict_exact", d.get("exact_supported"))
            require(strict == target and d["negative"] == d["negative_exact"], name + " final")
            for attr in (
                "wrong",
                "multiple",
                "at_dash",
                "at_missing",
                "physical_wrong_polarity",
                "physical_wrong_value",
                "physical_wrong_owner",
                "reused_word_ids",
                "reused_reference",
            ):
                require(d.get(attr, 0) == 0, name + " " + attr)
            total.update(
                pages=d["pages"],
                eligible=target,
                negative=d["negative"],
                outside=d["outside"],
                exact=strict,
            )
            for who in ("decision", "finance", "native"):
                base = first["arms"][who]["total"]
                total["first_" + who] += base.get("strict_exact", base.get("exact_supported"))
            if family == ISSUERS:
                stats = end["transitions"]["total"]
                require(stats["native_lost"] == stats["finance_lost"] == 0, name)
                total.update(
                    from_neither=stats["decision_from_neither"],
                    unlocated=d["physical_unlocated"],
                    nonunique=d["nonunique_targets"],
                )
        print("Issuers" if family == ISSUERS else "Federal", dict(total))
    for name, counts in read(REPORT / "RETENTION.json").items():
        require(
            counts["retained_signed_source"] + counts["lost_signed_source"]
            == counts["prior"]
            == tip[name]["run"]["totals"]["finance"]["figures"],
            name,
        )
        require(
            counts["retained_signed_source"] + counts["new_signed_source"]
            == counts["current"]
            == tip[name]["run"]["totals"]["decision"]["figures"],
            name,
        )
    repeat = read(REPORT / "REPEAT.json")
    require(
        repeat["score"] == tip["temporal"]["checked_scores"]["arms"]["checked"]["total"]
        and repeat["projections"] == 20,
        "Fresh parse",
    )
    verify_confirmation(inputs, repeat["executable"])
    print("Receipts reconciled", 2 + sum(map(len, releases.values())))


if __name__ == "__main__":
    verify()
