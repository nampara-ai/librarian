"""Validate the FB-02 experiment inventory and totals offline using the standard library."""

import hashlib
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
DATA = HERE.parents[2] / "review/records/receipts"
PANELS = (
    ("receipts10", "first", "first", "lookup", "frozen", 615, 197),
    ("receiptconfirm", "confirm", "confirmation", "lookup-confirm", "frozen2", 465, 465),
    ("receiptlast", "last", "last", "lookup-last", "frozen3", 334, 97),
)
OLD = "fresh replication finalfresh pages parallel finalpages header9 headrep9 headlast9 dots9 dotrep9".split()


def require(ok, what):
    if not ok:
        raise ValueError(what)


def read(name):
    return json.loads((DATA / (name + ".json")).read_bytes())


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def digest(obj):
    return hashlib.sha256(
        (json.dumps(obj, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n").encode()
    ).hexdigest()


def combine(parts):
    c = Counter()
    for v in parts:
        c.update(v)
    return dict(c)


def policy():
    files = (
        (HERE, "pipeline census ownership residual denomination held"),
        (BENCH / "forensic_witness", "cash measure custody binding omissions windows"),
        (BENCH / "forensic_instances", "annual_rows ledger leaders roll score spans"),
    )
    return {n + ".py": sha(folder / (n + ".py")) for folder, group in files for n in group.split()}


def registered(study):
    p = BENCH / ("instance_" + study)
    for line in (p / "SOURCE.sha256").read_text().splitlines():
        expected, path = line.split(maxsplit=1)
        require(sha(HERE.parents[2] / path) == expected, path)


def grade(name, study, reader):
    item = read(name)
    manifest = json.loads((BENCH / ("instance_" + study) / "inputs.json").read_bytes())
    require(item["manifest"] == digest(manifest) and item["study"] == study, name)
    require(item["policy"] == reader and item["script"] == sha(HERE / "grade.py"), name)
    docs = item["details"]
    require(docs.keys() == manifest["sources"].keys(), name)
    require(combine(d["stats"] for d in docs.values()) == item["stats"], name)
    for arm in ("incoming", "checked"):
        totals = combine(v[arm] for d in docs.values() for v in d["pages"].values())
        require(totals == item["counts"][arm], name)
    return item


def scoped(name, g):
    x = read(name)
    folder = BENCH / ("instance_" + g["study"])
    require(x["manifest"] == sha(folder / "inputs.json"), name)
    require(x["script"] == sha(BENCH / "instance_receipts10/lookup.py"), name)
    if g["study"] != "receipts10":
        require(x["launcher"] == sha(folder / "lookup.py"), name)
    require(x["records"].keys() == {k for d in g["details"].values() for k in d["pages"]}, name)
    for key, rec in x["records"].items():
        require(rec["index"] == g["details"][key.split("@")[0]]["output"], (key, name))
    totals = combine(d["stats"] for d in x["records"].values())
    require(totals == x["totals"] and totals["targets"] == g["counts"]["checked"]["targets"], name)
    return x


def publisher(reader):
    first = Counter()
    current = Counter()
    lookups = Counter()
    for study, tag, old, query, lock, signed, scope in PANELS:
        registered(study)
        a = grade(old, study, read(lock))
        x = scoped(query, a)["totals"]
        require((x["signed_exact"], x["scoped_exact"]) == (signed, scope), query)
        first.update(
            signed=x["signed_exact"],
            scoped=x["scoped_exact"],
            incoming=a["counts"]["incoming"]["exact"],
        )
        b = grade("current/grade-" + tag, study, reader)
        require(
            a["projection"] == b["projection"]
            and a["counts"]["incoming"] == b["counts"]["incoming"],
            tag,
        )
        y = scoped("current/final-" + tag, b)
        z = y["totals"]
        c = b["counts"]["checked"]
        require(z["signed_exact"] == z["scoped_exact"] == c["targets"] == c["exact"], tag)
        require(z["complete_scoped"] == c["rows"] and z["claimed_absent"] == 0, tag)
        current.update(c)
        for q in y["queries"]:
            if q["present"]:
                require(q["stats"]["complete_scoped"] == 1, tag)
            else:
                require(q["released"] is False, tag)
            lookups.update([q["present"]])
    require(first == dict(incoming=1416, signed=1414, scoped=759), first)
    require(lookups == {True: 9, False: 9}, lookups)
    for key, n in dict(
        rows=520,
        targets=1428,
        negative=664,
        negative_exact=664,
        absent=132,
        unknown_label=24,
        claimed_absent=0,
        wrong_sign=0,
        wrong_value=0,
        reused=0,
        duplicate=0,
    ).items():
        require(current[key] == n, (key, current[key]))
    for run, lookup, study, lock in [
        ("replay", "lookup-replay", "receipts10", "frozen2"),
        ("repair", "lookup-repair", "receiptconfirm", "frozen3"),
    ]:
        t = scoped(lookup, grade(run, study, read(lock)))["totals"]
        require(t["scoped_exact"] == t["targets"], lookup)
    e = read("extra")
    require(
        e["script"] == sha(HERE / "reconcile.py") and set(e["indices"]) == {"q2", "q3"}, "extra"
    )
    for key, h in e["indices"].items():
        require(h == read("current/grade-confirm")["details"][key]["output"], key)
    require(
        e["stats"]
        == dict(matched_amounts=24, matched_rows=8, unqualified_refused=8, verified_sums=12),
        "appendix",
    )
    registered("receiptscale")
    p = BENCH / "instance_receiptscale"
    x = read("scale-transfer")
    require(
        x["policy"] == reader
        and x["manifest"] == sha(p / "inputs.json")
        and x["registration"] == sha(p / "SOURCE.sha256"),
        "transfer",
    )
    for key, good in [("incoming", 0), ("selected", 3)]:
        t = x["counts"][key]
        require(t["signed_exact"] == t["targets"] == 6 and t["physical_scoped"] == good, key)


def transfer(reader):
    trace = read("diagnose")
    require(trace["script"] == sha(BENCH / "instance_receiptscale/diagnose.py"), "trace code")
    for key, n, after in (("s0", 7, 7), ("s1", 9, 0)):
        d = trace["details"][key]
        require(
            d["proposal"]["issuer_exact"]
            and d["proposal"]["context_word_count"] == n
            and d["after"]["context_word_count"] == after
            and d["after"]["issuer_exact"] == bool(after),
            key,
        )
    for study, initial, trial, number, pre, post in [
        ("receiptscale", "scale-transfer", "caption-replay", 6, 6, 3),
        ("receiptguard", "guard-transfer", "guard-check", 12, 10, 12),
    ]:
        registered(study)
        base = read(initial)
        folder = BENCH / ("instance_" + study)
        require(
            base["manifest"] == sha(folder / "inputs.json")
            and base["registration"] == sha(folder / "SOURCE.sha256")
            and base["policy"] == reader,
            initial,
        )
        for arm, signed, scoped in (("incoming", pre, 0), ("selected", number, post)):
            stats = combine(item[arm]["stats"] for item in base["details"].values())
            require(
                stats == base["counts"][arm]
                and stats["physical_scoped"] == scoped
                and stats["signed_exact"] == signed
                and stats["targets"] == number,
                initial,
            )
        check = read(trial)
        require(
            check["baseline"] == sha(DATA / (initial + ".json"))
            and check["projection"] == base["projection"]
            and check["script"] == sha(HERE / "caption_trial.py")
            and check["selector"] == sha(HERE / "caption.py")
            and check["evaluator"] == sha(folder / "probe.py"),
            trial,
        )
        require(
            check["cases"].keys() == base["details"].keys()
            and check["selected"] == combine(s["stats"] for s in check["cases"].values()),
            trial,
        )
        require(
            check["selected"]["physical_scoped"] == number
            and len(check["changed"]) == int(post != number),
            trial,
        )
    audit = read("caption-audit")
    require(
        audit["reader"] == reader
        and audit["script"] == sha(HERE / "caption_audit.py")
        and audit["selector"] == sha(HERE / "caption.py"),
        "caption code",
    )
    require(
        set(audit["details"])
        == {"scale"}
        | {"current/grade-" + p[1] for p in PANELS}
        | {"final-archive/" + p for p in OLD},
        "inventory",
    )
    for k, v in audit["details"].items():
        require(v["projection"] == read("scale-transfer" if k == "scale" else k)["projection"], k)
        require(v["changed"] == (["s1"] if k == "scale" else []), k)
    proof = audit["proof_tests"]["s1"]
    require(
        len(proof) == 15 and proof["synthetic_issuer"] and sum(proof.values()) == 1,
        "proof controls",
    )


def regression(reader):
    total = Counter()
    for k in OLD:
        old = grade("archive/" + k, k, read("frozen3"))
        new = grade("final-archive/" + k, k, reader)
        require(old["projection"] == new["projection"] and old["counts"] == new["counts"], k)
        for name, doc in new["details"].items():
            require(doc["pages"] == old["details"][name]["pages"], (k, name))
        total.update(new["counts"]["checked"])
    require((total["targets"], total["exact"], total["held"]) == (7096, 7067, 5), total)
    w = read("whole")
    require(w["policy"] == reader and w["script"] == sha(HERE / "whole.py"), "whole")
    a = read("current/grade-first")
    require(w["manifest"] == a["manifest"] and w["counts"] == a["counts"]["checked"], "whole keys")
    docs = w["documents"]
    require(len(docs) == 3 and sum(v["pages"] for v in docs.values()) == 698, "report size")
    for group, field in [("checks", "checks"), ("counts", "grade")]:
        require(
            combine(m[field] for d in docs.values() for m in d["marked"].values()) == w[group],
            group,
        )
    require(w["checks"]["scoped_exact"] == w["checks"]["targets"] == 615, "whole scope")
    gap = read("gap")
    for k in OLD[:6]:
        require(gap[k]["projection"] == read("final-archive/" + k)["projection"], k)
    c = combine(x["stats"] for x in gap.values())
    for key, n in dict(
        documents=37,
        interior=1403,
        localized=845,
        replay_localized=1114,
        false_unique=37,
        blocked=26,
        replay_blocked=37,
        replay_explicit=37,
        original_added_holds=0,
    ).items():
        require(c[key] == n, (key, c[key]))


def controls(reader):
    before = read("identity-before")
    after = read("identity-after")
    full = read("composed")
    census = read("census_trial")
    require(
        after["script"] == sha(HERE / "identity_trial.py") and after["reader"] == reader["cash.py"],
        "identity",
    )
    require(full["script"] == sha(HERE / "composed.py") and full["policy"] == reader, "composition")
    for arm, key in [("native", "native"), ("direct", "adapter")]:
        for result, good, bad in [(before, 5, 6), (after, 6, 0)]:
            cases = result["cases"]
            require(len(cases) == 15 and sum(c["valid"] for c in cases.values()) == 6, arm)
            for valid, n in [(True, good), (False, bad)]:
                require(
                    sum(c[arm]["released"] == 15 for c in cases.values() if c["valid"] == valid)
                    == n,
                    arm,
                )
        require(after["totals"][arm]["tamper_rejected"] == 18, arm)
        require(census["totals"][arm]["original"]["wrong_year"] == 36, arm)
        counts = combine(x[arm]["counts"] for x in full["panels"].values())
        require(
            counts
            == full["totals"][arm]
            == dict(targets=504, exact=486, wrong_value=0, wrong_year=0, held=12, missing=6),
            arm,
        )
        for tag, row in full["panels"].items():
            require(row["source"] == census["panels"][tag]["source"], tag)
            if tag not in {"repeat_heading", "history", "close_header"}:
                require(row[arm]["bare"] is None, tag)
        owner = read("ownership_trial")[key]
        s = owner["stacked"]
        require(s["clean"]["candidate"] == {"exact": 30}, key)
        require(s["other_scale"]["candidate"] == dict(exact=9, held=21), key)
        require(s["other_header"]["candidate"] == dict(exact=21, held=9), key)
        props = [q for case in owner.values() for q in case.get("proposals", {}).values()]
        require(len(props) == 9 and all(q["expected"] == q["candidate"] for q in props), key)


if __name__ == "__main__":
    current = policy()
    publisher(current)
    transfer(current)
    regression(current)
    controls(current)
    print("FB-02 receipts verified. Initial 1414 signed, 759 scoped. Replay 1428 scoped.")
    print(
        "Archive 7067/7096. Separate scale probe 3/6. Synthetic and deletion controls reconciled."
    )
