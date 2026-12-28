"""Check the local study index and shared-input invariants without private PDFs."""

import hashlib
import json
import subprocess
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
RESULTS = TOOLS.parents[2] / "review/records/forensics/results"


def original_source(name):
    # The bridge adds a projection callback. Validate the earlier report
    # against the actual per-study source when running in a newer checkout.
    if name == "reader.py":
        return subprocess.check_output(
            [
                "git",
                "show",
                "ab936c1e6c0fadc9775200d8b335730d73d53b3a:tools/bench/forensics/reader.py",
            ],
            cwd=TOOLS,
        )
    return (TOOLS / name).read_bytes()


def read(name):
    return json.loads((RESULTS / (name + ".json")).read_text())


def require(check, message):
    if not check:
        raise ValueError(message)


def amount(study, panel, arm):
    baseline = arm in {"branch", "peer"}
    score = panel.get(arm, panel["first"])
    if study == "reserve":
        return score["results"]["all"]["baseline" if baseline else "candidate"]["exact"]
    if study in {"canada", "treasury"}:
        side = {"peer": "root", "branch": "base"}.get(arm, "candidate")
        counts = score["arms"][side]["total"]
        return counts.get("full_path", counts)["exact"]
    if study == "bank":
        return score["evaluation"]["strict"]["exact"]
    if study == "signs":
        return score["totals"]["owner_exact"]
    total = score["total"]
    return total["strict_exact" if study in {"signcheck", "audit", "safety"} else "exact"]


def main():
    index = read("index")
    require(
        set(index) == {p.stem for p in RESULTS.glob("*.json")} - {"runtime", "index"}, "inventory"
    )
    builds = {"branch": set(), "peer": set()}
    for name, expected in index.items():
        panel = read(name)
        runs = panel["runs"]
        require(set(expected) == {"branch", "peer", "first", "replay", "guarded"}, name)
        require(
            set(runs) == set(expected) - ({"replay"} if name in {"audit", "safety"} else set()),
            name,
        )
        require(len({r["layout_set"] for r in runs.values()}) == 1, name + " layout")
        for arm in builds:
            builds[arm].add(runs[arm]["executable"])
        for field in ["documents", "pages", "limits"]:
            require(len({r["totals"][field] for r in runs.values()}) == 1, name + " " + field)
        require(runs["guarded"]["totals"]["limits"] == 0, name + " limits")
        for arm, count in expected.items():
            require(count == amount(name, panel, arm), name + " " + arm)
        raw = runs.get("replay", runs["first"])["totals"]
        policy = runs["guarded"]
        require(policy["complete_paths"], name + " policy")
        require(
            raw["figures"] == policy["totals"]["figures"] + policy["totals"]["withheld_figures"],
            name + " inventory",
        )
        for tool, digest in policy["tools"].items():
            require(hashlib.sha256(original_source(tool)).hexdigest() == digest, name + " " + tool)
    for arm, binaries in builds.items():
        require(len(binaries) == 1 and None not in binaries, arm)
    runtime = read("runtime")
    require(
        len(
            {r["stats"]["output_set"] for r in runtime["treasury"]}
            | {read("treasury")["runs"]["replay"]["output_set"]}
        )
        == 1,
        "timing output",
    )
    for name, pair in runtime["integrity"].items():
        require(
            pair["guarded"]["layout_set"] == pair["unguarded"]["layout_set"],
            name + " native layout",
        )
        require(all(r["totals"]["limits"] == 0 for r in pair.values()), name + " limits")
    print(f"Checked {len(index)} study summaries and {len(runtime['integrity'])} stability panels.")


if __name__ == "__main__":
    main()
