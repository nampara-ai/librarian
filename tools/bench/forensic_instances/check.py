"""Cross-check the stored study, source locks and projection lineage without raw filings."""

import hashlib
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
STUDY = ROOT / "review/records/instances"
PREVIOUS = STUDY.parent / "arbitration"


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def require(check, context):
    if not check:
        raise ValueError(f"Study mismatch in {context}")


def verify_tests(tests, receipt):
    raw = json.dumps(receipt, sort_keys=True) + "\n"
    require(tests["receipt"] == hashlib.sha256(raw.encode()).hexdigest(), "test input")
    require(tests["script"] == digest(HERE / "intervene.py"), "interventions")
    return tests["stats"]


def main():
    binary = read(PREVIOUS / "REPEAT.json")["executable"]
    inputs = read(PREVIOUS / "results/final/temporal.json")["run"]["inputs"]
    versions = {
        key: digest(HERE / key) for key in ("annual_rows.py", "ledger.py", "roll.py", "spans.py")
    }
    # Archived results precede the full-report appendix fix. Keep the
    # original input pinned for these receipts; the witness study pins the new reader.
    versions["annual_rows.py"] = "1ad19aa9c04a774faf18378e1f2076ec2dd9963b74d64ef39cf76aadc35629e4"
    totals = Counter()
    expected = {
        "fresh": (808, 808, 1033, 1033),
        "pages": (166, 166, 192, 192),
        "replication": (845, 929, 947, 947),
        "parallel": (71, 71, 125, 125),
        "finalfresh": (537, 537, 537, 605),
        "finalpages": (135, 135, 135, 135),
    }
    for name, truth in expected.items():
        folder = HERE.parent / ("instance_" + name)
        lock = read(folder / "inputs.json")
        first = read(STUDY / "first" / (name + ".json"))
        run = read(STUDY / "runs" / (name + ".json"))
        current, pair, exe = run["current"], run["paired"], run["executable"]
        for k in ("parser", "pdfium", "records"):
            require(exe[k] == binary[k], (name, k))
        require(inputs == run["inputs"], (name, "arbitration"))
        require(
            run["audit"]["script"]
            == exe["certify.py"]
            == digest(HERE.parent / "forensic_arbiter/certify.py"),
            name,
        )
        require(run["baseline"]["decision"] == run["audit"]["prior"], name)
        require(first["receipt"]["code"].items() <= exe.items(), (name, "first policy"))
        require(first["scorer"] == exe["score.py"], (name, "first scorer"))
        require(current["scorer"] == digest(HERE / "score.py"), (name, "scorer"))
        require(current["receipt"]["code"] == versions, name)
        require(pair["script"] == digest(HERE / "paired.py"), name)
        require(pair["candidate"] == current["receipt"]["current"], name)
        for run_score in (first, current):
            require(run_score["study"] == name, name)
            require(
                run_score["reference"] == lock.get("truth", lock.get("lock")), (name, "reference")
            )
            require(
                run_score["anchors"] == lock.get("label_boxes", lock.get("label_lock")),
                (name, "anchors"),
            )
            require(run_score["receipt"]["prior"] == pair["base"] == run["audit"]["checked"], name)
        if name.startswith("final"):
            require(first == current, (name, "sealed grade"))
        for group, data in pair["counts"].items():
            key = "total" if group == "issuer" else group
            start = first["counts"][key]
            end = current["counts"][key]
            require(start["targets"] == data["targets"] == end["targets"], name)
            require(end["exact"] == data["current"] and not data["pages_lost"], name)
            require(
                end["negative_exact"] == data["current_negative"]
                and end["repeated_exact"] == data["current_repeated"],
                name,
            )
            if group == "opening":
                require(data["prior"] == start["exact"] == end["exact"] == end["targets"], name)
            else:
                require(
                    (data["prior"], start["exact"], end["exact"], end["targets"]) == truth, name
                )
        totals.update(verify_tests(run["tests"], current["receipt"]))

    leader = read(STUDY / "leader/transfer.json")
    require(leader["reader"] == digest(HERE / "leaders.py"), "leader policy")
    require(
        leader["manifest"] == digest(HERE.parent / "instance_leaders/inputs.json"), "leader inputs"
    )
    require(
        leader["counts"]["previous"] == leader["counts"]["proposed"]
        and leader["counts"]["proposed"]["exact"] == 271,
        "related pages",
    )
    totals.update(verify_tests(read(STUDY / "leader-mut.json"), leader["base"]))
    require(
        totals
        == Counter(
            same_label_exchanges=112,
            ambiguous_lookup_refused=61,
            explicit_lookup=61,
            year_reversals_rejected=55,
            wrong_layout_rejected=40,
            subtotal_sign_mutations_rejected=12,
        ),
        "interventions",
    )
    for trial, exact in (("development1", 598), ("development2", 605)):
        d = read(STUDY / "leader" / (trial + ".json"))
        require(
            d["counts"]["previous"]["exact"] == 537 and d["counts"]["proposed"]["exact"] == exact,
            trial,
        )
    require(
        d["reader"] == leader["reader"]
        and d["checks"]["marker_vetoes"] == 52
        and d["checks"]["detached_vetoes"] == 13,
        "leader vetoes",
    )
    for test in ("proof-test", "projection-test"):
        t = read(STUDY / (test + ".json"))
        require(t["script"] == digest(HERE / "attack_cases.py"), test)
    require(
        read(STUDY / "proof-test.json")["stats"]
        == dict(
            changed_last_place=43,
            swapped_periods=2,
            offsetting_pair_blocked_by_source=1,
            offsetting_pair_survives_arithmetic=1,
        ),
        "subtotal",
    )
    controls = read(STUDY / "controls.json")
    sweep = read(STUDY / "leader/sweep.json")
    require(len(controls) == 14 and controls.keys() == sweep.keys(), "archive panels")
    for name, item in controls.items():
        version = "confirmation" if name in ("locked", "lockedgov") else "final"
        audit = read(PREVIOUS / "results" / version / (name + ".json"))["audit"]
        s = sweep[name]
        require(item["prior"] == audit["checked"] and item["code"] == versions, name)
        require((item["current"] != item["prior"]) == (name in ("counter", "pb-table")), name)
        require(
            s["current"] == item["current"] == s["extra"]
            and s["stats"] == dict(changed=0, documents=item["stats"]["documents"]),
            name,
        )
        require(s["script"] == digest(HERE / "sweep.py") and s["leader"] == leader["reader"], name)
    prior = read(STUDY / "prior-grades.json")
    require(
        sum(c["exact"] for c in prior.values()) == 5327
        and all(c["exact"] == c["targets"] for c in prior.values()),
        "legacy grades",
    )
    print("Six paired panels verified. Intervention counts", dict(totals))
    print("Archive document entries checked", sum(d["stats"]["documents"] for d in sweep.values()))


if __name__ == "__main__":
    main()
