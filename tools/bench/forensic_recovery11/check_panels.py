"""Audit FB-03 archived scores, first passes and deletion receipts without the PDFs."""

import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
ROOT = BENCH.parents[1]
DATA = ROOT / "review/records/recovery11"
OLDER = DATA.parent / "receipts"
OLD = "fresh replication finalfresh pages parallel finalpages".split()
HEADER = "header9 headrep9 headlast9 dots9 dotrep9".split()
REPLAYS = {"receipts10": "first", "receiptconfirm": "confirm", "receiptlast": "last"}
ARMS = ("incoming", "prior", "checked")
KINDS = ("interior", "edge", "pair", "schedule")


def require(ok, detail):
    if not ok:
        raise ValueError(detail)


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read(name, root=DATA):
    return json.loads((root / (name + ".json")).read_bytes())


def combine(items):
    out = Counter()
    for c in items:
        out.update(c)
    return dict(out)


def policies():
    old, new = read("freeze"), read("freeze2")
    require(
        sha(DATA / "freeze.json")
        == "3ae3e7776818ff4d6170b0d09d0fce295d6e8fba6a5adbf2b8579087b112924f",
        "initial lock",
    )
    require(
        sha(DATA / "freeze2.json")
        == "4c2a3c45f21a2d425b5c9cf25ddf4d00fa54ee2eb81498ab0771c13ce2b8d28e",
        "replay lock",
    )
    require(
        old["base"] == new["base"]
        and {k for k, v in old["recovery"].items() if v != new["recovery"][k]}
        == {"absent.py", "bands.py"},
        "policy delta",
    )
    for k, v in new["base"].items():
        matches = [BENCH / ("forensic_" + s) / k for s in ("instances", "witness", "receipts")]
        require(any(p.is_file() and sha(p) == v for p in matches), k)
    for k, v in new["recovery"].items():
        require(sha(HERE / k) == v, k)
    return old, new


def grade(name, study, lock):
    folder = BENCH / ("instance_" + study)
    for line in (folder / "SOURCE.sha256").read_text().splitlines():
        expected, path = line.split(maxsplit=1)
        require(sha(ROOT / path) == expected, path)
    manifest = read("inputs", folder)
    canonical = (
        json.dumps(manifest, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n"
    ).encode()
    g = read(name)
    require(g["manifest"] == hashlib.sha256(canonical).hexdigest() and g["study"] == study, name)
    require(g["policy"] == lock and g["script"] == sha(HERE / "trial11.py"), name)
    docs = g["details"]
    require(
        docs.keys() == manifest["sources"].keys()
        and g["stats"] == combine(x["stats"] for x in docs.values()),
        name,
    )
    prev = None
    if study in REPLAYS or study in OLD + HEADER:
        ref = "current/grade-" + REPLAYS[study] if study in REPLAYS else "final-archive/" + study
        prev = read(ref, OLDER)
        for k in ("projection", "manifest", "study"):
            require(g[k] == prev[k], (name, k))
        require(prev["policy"] == lock["base"], name)
    pages = {}
    for key, z in docs.items():
        changes = {"lost_rows": 0}
        if (study, key) in {("header9", "h4"), ("headrep9", "r6")}:
            changes.update(changed_rows=1)
        require(z["changes"] == changes, (name, key, z["changes"]))
        if prev:
            ref = prev["details"][key]
            require(z["prior"] == ref["output"] and z["pages"].keys() == ref["pages"].keys(), key)
        for pn, arms in z["pages"].items():
            require(pn not in pages and set(arms) == set(ARMS), (name, pn))
            pages[pn] = arms
            c = arms["checked"]
            if prev:
                prior = ref["pages"][pn]
                require(
                    arms["prior"] == prior["checked"] and arms["incoming"] == prior["incoming"],
                    (name, pn),
                )
            else:
                require(arms["incoming"] == arms["prior"] == c, (name, pn))
            require(c["missing"] == (24 if (study, pn) == ("headrep9", "r4@2") else 0), pn)
            require(
                c["unknown_label"]
                == (
                    {
                        ("receiptconfirm", "q2"): 12,
                        ("receiptconfirm", "q3"): 12,
                        ("filing11", "c0"): 12,
                    }.get((study, pn), 0)
                ),
                pn,
            )
            require(
                c["exact"] + c["missing"] == c["targets"] and c["negative_exact"] == c["negative"],
                pn,
            )
            require(
                all(
                    c[k] == 0
                    for k in (
                        "held",
                        "duplicate",
                        "claimed_absent",
                        "reused",
                        "wrong_value",
                        "wrong_sign",
                        "unknown_period",
                        "unsupported",
                    )
                ),
                pn,
            )
            require(c["exact"] >= arms["prior"]["exact"], pn)
    require(g["counts"] == {arm: combine(z[arm] for z in pages.values()) for arm in ARMS}, name)
    return g


def lookup(name, g, pairs):
    result = read(name)
    root = BENCH / ("instance_" + g["study"])
    require(result["manifest"] == sha(root / "inputs.json"), name)
    require(result["script"] == sha(BENCH / "instance_receipts10/lookup.py"), name)
    if g["study"] != "receipts10":
        require(result["launcher"] == sha(root / "lookup.py"), name)
    records = result["records"]
    require(records.keys() == {p for x in g["details"].values() for p in x["pages"]}, name)
    for k, r in records.items():
        d = g["details"][k.split("@")[0]]
        require(r["index"] == d["output"], (name, k))
        t = r["stats"]
        c = d["pages"][k]["checked"]
        require(
            t["signed_exact"] == t["scoped_exact"] == t["targets"] == c["targets"]
            and t["complete_scoped"] == c["rows"]
            and t["claimed_absent"] == 0,
            (name, k),
        )
    require(result["totals"] == combine(x["stats"] for x in records.values()), name)
    require(
        Counter(q["present"] for q in result["queries"]) == Counter({True: pairs, False: pairs}),
        name,
    )
    for q in result["queries"]:
        require(
            q["stats"]["complete_scoped"] == 1 if q["present"] else q["released"] is False, name
        )


def deletion(name, lock, keys, grades):
    d = read(name)
    require(d["script"] == sha(HERE / "deletions.py") and d["policy"] == lock, name)
    require(d["panels"].keys() == set(keys), name)
    sums = defaultdict(Counter)
    for study, panel in d["panels"].items():
        require(panel["projection"] == grades[study]["projection"], study)
        counts = panel["counts"]
        require(counts.keys() == {"clean", *KINDS}, study)
        c = counts["clean"]
        require(
            c["documents"] == len(grades[study]["details"])
            and c["refused"] == 0
            and c["flags"]
            == {"finalfresh": 27 if name.startswith("next-") else 0, "receiptconfirm": 4}.get(
                study, 0
            ),
            study,
        )
        n = counts["schedule"]["targets"]
        require(n == counts["edge"]["targets"] + counts["interior"]["targets"] <= c["rows"], study)
        require(
            counts["pair"]["edits"] == n - c["tables"]
            and counts["schedule"]["edits"] == c["tables"],
            study,
        )
        for kind in KINDS:
            z = counts[kind]
            if kind != "schedule":
                require(z["targets"] == z["edits"] * (2 if kind == "pair" else 1), study)
            require(z["localized"] == z["matched_amount_groups"] <= z["targets"], study)
            require(
                z.get("explicit_same", 0) == z.get("false_unique", 0) >= z.get("blocked", 0), study
            )
            if name.startswith("next-"):
                require(
                    z["localized"] == z["targets"]
                    and z["other_flags"] == 0
                    and z.get("blocked", 0) == z.get("false_unique", 0),
                    (study, kind),
                )
        for k, v in counts.items():
            sums[k].update(v)
    require({k: dict(v) for k, v in sums.items()} == d["totals"], name)
    return sums


def wrap(grades, lock):
    artifact = read("wrap")
    require(
        artifact["policy"] == lock
        and artifact["wrapper"] == sha(HERE / "wrap11.py")
        and artifact["script"] == sha(HERE / "wrap_trial.py"),
        "leader audit",
    )
    names = {"finalfresh", "dots9", "dotrep9", "receiptconfirm", "second11", "negative"}
    require(artifact["panels"].keys() == names, "leader inventory")
    totals = Counter()
    for study, group in artifact["panels"].items():
        docs = group["details"]
        if study == "negative":
            require(set(docs) == {"n0", "n1"}, study)
        else:
            g = grades[study]
            require(
                group["projection"] == g["projection"] and docs.keys() == g["details"].keys(), study
            )
            for key, d in docs.items():
                require(d["checked"] == g["details"][key]["output"], (study, key))
        counts = Counter()
        for key, d in docs.items():
            for mode, prefix in (("native", ""), ("erased", "erased_")):
                c = Counter(d[mode])
                require(
                    c["after"] == c["missing"] == c["locations"] + c["qualifiers"]
                    and c["amount_groups"] == c["amounts"],
                    (key, mode),
                )
                require(
                    c["aliases"] == c["matched_aliases"]
                    and c["qualifiers"] == c["matched_qualifiers"]
                    and not c["new_refusal"],
                    key,
                )
                require(
                    c["collision_blocked"]
                    == c["address_preserved"]
                    == 2 * c["aliases"] + c["qualifiers"],
                    key,
                )
                if study == "negative":
                    require(not any(c.values()), key)
                counts.update({prefix + k: v for k, v in c.items()})
        require(dict(counts) == group["totals"], study)
        totals.update(counts)
    expected = dict(
        available=773,
        before=37,
        after=38,
        amounts=95,
        aliases=1,
        erased_before=827,
        erased_after=831,
        erased_amounts=2185,
        erased_aliases=1,
        erased_qualifiers=3,
    )
    require(all(totals[k] == v for k, v in expected.items()), "leader results")


def main():
    initial, current = policies()
    archive = OLD + HEADER + list(REPLAYS)
    require({p.stem for p in (DATA / "archive").glob("*.json")} == set(archive), "archive")
    grades = {k: grade("archive/" + k, k, current) for k in archive}
    for k, tag in REPLAYS.items():
        lookup("lookup-" + tag, grades[k], 5 if tag == "first" else 2)
        require(read("lookup-" + tag) == read("current/final-" + tag, OLDER), k)
    scores = {k: combine(g["counts"][k] for g in grades.values()) for k in ARMS}
    require(
        [s["exact"] for s in scores.values()] == [7583, 8495, 8500]
        and scores["checked"]["targets"] == 8524
        and scores["checked"]["negative"] == 3905,
        "archive scores",
    )
    first = grade("first", "filing11", initial)
    lookup("lookup", first, 2)
    for tag, study, q, n, neg, absent in (
        ("replay", "filing11", "lookup-replay", 648, 277, 96),
        ("second", "second11", "second-lookup", 236, 111, 49),
    ):
        g = grades[study] = grade(tag, study, current)
        lookup(q, g, 2 if tag == "replay" else 0)
        c = g["counts"]["checked"]
        require((c["targets"], c["negative"], c["absent"]) == (n, neg, absent), study)
    require(
        dict(first, policy=current) == grades["filing11"]
        and read("lookup") == read("lookup-replay"),
        "filing11 replay",
    )
    wrap(grades, current)
    totals = defaultdict(Counter)
    for tag, keys in (
        ("old", OLD),
        ("replay", list(REPLAYS)),
        ("filing11", ["filing11"]),
        ("second", ["second11"]),
    ):
        final = deletion("next-" + tag, current, keys, grades)
        if tag != "second":
            old = deletion("removal-" + tag, initial, keys, grades)
            require(dict(old["clean"], flags=final["clean"]["flags"]) == dict(final["clean"]), tag)
            expected = {
                "old": [1403, 99, 2902, 18],
                "replay": [496, 26, 1018, 0],
                "filing11": [238, 14, 490, 0],
            }
            require([old[k]["localized"] for k in KINDS] == expected[tag], tag)
            for k in KINDS:
                for key in ("targets", "edits", "false_unique"):
                    require(old[k][key] == final[k][key], (tag, k, key))
        for k, v in final.items():
            totals[k].update(v)
    require([totals[k]["targets"] for k in KINDS] == [2228, 145, 4600, 2373], "deleted positions")
    require(
        sum(totals[k]["false_unique"] for k in KINDS) == 163
        and totals["clean"]["available"] == 2312,
        "queries",
    )
    print(
        "FB-03 verified 14 archive panels, two new panels, seven deletion reports and six lookup reports."
    )


if __name__ == "__main__":
    main()
