"""Offline consistency check for the financial evidence study. Requires no PDFs."""

import hashlib
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
DATA = BENCH.parents[1] / "review/records/witness"
INST = BENCH / "forensic_instances"
CASH = ("header9", "headrep9", "headlast9")
DOTS = ("dots9", "dotrep9")
OLD = ("fresh", "pages", "replication", "parallel", "finalfresh", "finalpages")


def require(ok, what):
    if not ok:
        raise ValueError(what)


def read(name):
    return json.loads((DATA / (name + ".json")).read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def digest(obj):
    raw = json.dumps(obj, ensure_ascii=False, allow_nan=False, sort_keys=True) + "\n"
    return hashlib.sha256(raw.encode()).hexdigest()


def verify():
    policy = {k: sha(HERE / k) for k in ("cash.py", "custody.py", "measure.py")}
    # The historical first pass used this exact cash reader at 020e02e.
    # The receipts study verifies the revised implementation separately.
    policy["cash.py"] = "39dfdd58ff4fd81dad75a7de714405fdc15cf28fa0399f6c1f0d59a7bb2f7f6d"
    policy.update(
        {
            k: sha(INST / k)
            for k in (
                "annual_rows.py",
                "ledger.py",
                "leaders.py",
                "roll.py",
                "score.py",
                "spans.py",
            )
        }
    )
    projections = []
    totals = Counter()
    unique = {}
    upstream = read("../instances/runs/fresh")["inputs"]
    for key in CASH + DOTS + OLD:
        x = read("windows/" + key)
        inputs = json.loads((BENCH / ("instance_" + key) / "inputs.json").read_bytes())
        require(x["manifest"] == digest(inputs) and x["study"] == key, key)
        require(
            x["code"] == policy
            and x["upstream"] == upstream
            and x["script"] == "2146a0d0e49da096f10ac31f0ffb00ce569144f3ee6bf631bf5acc2a71ba931f"
            and x["reader"] == sha(HERE / "context.py"),
            (key, "full file code"),
        )
        s = x["stats"]
        require(
            s["limits"] == s["pages_lost"] == 0
            and s["documents"] == len(x["documents"])
            and x["documents"].keys() == inputs["sources"].keys(),
            (key, "inventory"),
        )
        require(sum(a["pages"] for a in x["documents"].values()) == s["pages"], key)
        totals.update(s)
        for n, a in x["documents"].items():
            source = inputs["sources"][n]["sha256"]
            require(unique.setdefault(source, a["pages"]) == a["pages"], "inconsistent PDF length")
        if key in OLD:
            initial = read("whole/" + key)
            require(
                initial["inputs"] == x["manifest"]
                and initial["reader"] == x["reader"]
                and initial["script"] == sha(HERE / "measure.py"),
                key,
            )
        else:
            t = read("current/" + key)
            initial = read(key)
            require(
                t["inputs"] == initial["inputs"] == x["manifest"]
                and t["base"]["current"] == initial["base"]["current"],
                (key, "baseline"),
            )
            require(
                t["scorer"] == sha(HERE / "trial.py")
                and t["policy"] == policy
                and not t["stats"]["pages_lost"],
                key,
            )
            if key in CASH:
                projections.append(t["base"]["current"])
        for label, q in x["counts"].items():
            arm, kind = label.split("_")
            if key in OLD:
                if arm == "prior":
                    require(q == initial["counts"][kind], (key, kind))
                group = "old"
            else:
                group = "single" if key in DOTS else kind
                field = ("original" if arm == "prior" else "verified") + "_" + group
                require(q == t["counts"][field], (key, field, "context drift"))
            totals[group + "_" + arm] += q["exact"]
            if arm == "candidate":
                require(
                    all(
                        q[k] == 0
                        for k in (
                            "duplicate",
                            "claimed_absent",
                            "unknown_period",
                            "unknown_label",
                            "wrong_value",
                            "wrong_sign",
                            "reused",
                            "unsupported",
                        )
                    ),
                    (key, label),
                )
                require(q["exact"] + q["missing"] == q["targets"], label)
                totals[group + "_targets"] += q["targets"]
                totals[group + "_held"] += q["held"]
    for group, before, now, targets, held in (
        ("old", 4026, 4094, 4094, 0),
        ("opening", 1300, 1506, 1509, 3),
        ("continuation", 19, 626, 652, 2),
        ("single", 822, 841, 841, 0),
    ):
        require(
            [totals[group + "_" + k] for k in ("prior", "candidate", "targets", "held")]
            == [before, now, targets, held],
            group,
        )
    require(
        (totals["documents"], totals["pages"], len(unique), sum(unique.values()))
        == (61, 9882, 59, 9556),
        "files",
    )
    require((totals["proposed_pages"], totals["proposed_marked_pages"]) == (47, 30), "activation")
    require(
        read("header-first")["counts"]["continuation"]["current"] == 0
        and read("dots-first")["counts"]["proposed"]["exact"] == 463,
        "initial",
    )
    rep = read("headrep9")["documents"]
    require(
        [
            v["continuation"]["verified"].get("exact", 0)
            - v["continuation"]["original"].get("exact", 0)
            for _, v in sorted(rep.items())
        ]
        == [0] * 7 + [86],
        "transfer",
    )
    require(
        read("headlast9")["counts"]["verified_continuation"]["exact"] == 0, "initial bank trial"
    )
    challenge = read("current/challenge")
    require(
        challenge["projections"] == projections
        and challenge["script"] == sha(HERE / "challenge.py")
        and challenge["policy"] == policy,
        "challenge",
    )
    require(
        read("attacks")["stats"]["unrelated_admitted"] == 2
        and challenge["stats"]
        == dict(
            abstained=1,
            proved=14,
            originals=15,
            swapped_lanes=70,
            swaps_admitted=0,
            changed_closings=84,
            closing_admitted=0,
            unrelated_pairs=210,
            unrelated_admitted=0,
        ),
        "substitutions",
    )
    interventions = read("interventions")
    summed = Counter()
    for p in interventions["panels"].values():
        require(
            p["scripts"]
            == {
                "ledger.py": policy["ledger.py"],
                "custody.py": policy["custody.py"],
                "reader.py": sha(BENCH / "forensics/reader.py"),
                "attacks.py": sha(HERE / "attacks.py"),
            },
            "intervention code",
        )
        summed.update(p["stats"])
    require(
        dict(summed) == interventions["totals"]
        and summed["rows"] == summed["prior_open"] == summed["verified_open"] == 6762
        and summed["cells"] == 41698
        and not summed["new_cell_holds"],
        "accounting",
    )
    for name, count in dict(
        scale=92, year=2, neighbor=4, parentheses=79, prefix=30, suffix=36
    ).items():
        require(
            all(
                summed[name + "_" + k] == count
                for k in ("trials", "prior_accepted", "specific_veto")
            )
            and summed[name + "_verified_accepted"] == 0,
            name,
        )
    extra = read("extra")
    require(extra["script"] == sha(HERE / "extra.py"), "corroboration version")
    observed = Counter()
    addresses = set()
    for label, rec in extra["checks"].items():
        source = rec["source"]
        page = int(label.split("@")[1])
        require(
            0 < page <= unique[source] and (source, page) not in addresses, "extra page identity"
        )
        addresses.add((source, page))
        hits = rec["stats"]
        require(
            hits["full_lines"] + hits.get("placeholder_lines", 0) <= hits["rows"]
            and hits["full_amounts"] + hits.get("placeholder_amounts", 0) <= hits["amounts"],
            label,
        )
        observed.update(hits)
    require(
        dict(observed) == extra["stats"]
        and [observed[k] for k in ("pages", "rows", "amounts", "full_lines", "full_amounts")]
        == [9, 136, 363, 107, 321],
        "extra evidence",
    )
    require(
        (observed["placeholder_lines"], observed["placeholder_amounts"]) == (27, 40),
        "printed placeholders",
    )
    drops = read("deletions")
    total = Counter()
    require(drops["panels"].keys() == interventions["panels"].keys(), "deletion inventory")
    for name, d in drops["panels"].items():
        require(
            d["script"] == sha(HERE / "omissions.py")
            and d["projection"] == interventions["panels"][name]["projection"],
            name,
        )
        q = d["stats"]
        require(
            all(
                q[k] == interventions["panels"][name]["stats"][k]
                for k in ("documents", "rows", "cells")
            ),
            name,
        )
        require(q.get("missed", 0) + q.get("located", 0) == q.get("deletions", 0), name)
        total.update(q)
    require(
        dict(total) == drops["totals"]
        and total["withheld_rows"] == 0
        and total["annual_rows"] == 3569
        and total["sparse_rows"] == 636
        and total["located"] == 9287
        and total["missed"] == 3,
        "deletion totals",
    )
    holds = read("holds")
    require(
        holds["script"] == sha(HERE / "omissions.py")
        and holds["views"] == sha(HERE / "views.py")
        and holds["distinct"] == 16
        and holds["repeated"] == 2,
        "private views",
    )
    require(
        holds["stats"]["pages"] == totals["proposed_pages"]
        and holds["stats"]["rows"] == 1241
        and holds["stats"]["cells"] == 3037
        and holds["stats"]["unclaimed_tokens"] == 2,
        "view counts",
    )
    require(len(holds["holds"]) == holds["stats"]["withheld_rows"] == 1, "view holds")
    hold = holds["holds"][0]
    require(
        hold["source"] == extra["checks"]["h3@134"]["source"]
        and hold["page"] == 134
        and hold["columns"] == [1, 2],
        "partial row",
    )
    controls = read("controls")
    previous = read("../instances/controls")
    require(
        len(controls) == 14
        and sum(item["stats"]["documents"] for item in controls.values()) == 1366,
        "controls",
    )
    for k, p in controls.items():
        require(
            p["script"] == sha(HERE / "controls.py")
            and p["policy"] == policy
            and p["current"] == p["extra"] == previous[k]["current"]
            and not p["stats"]["changed"],
            k,
        )
    print(
        "Verified exposure history, full reports, signed amounts, custody challenges and controls."
    )


if __name__ == "__main__":
    verify()
