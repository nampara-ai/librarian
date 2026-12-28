"""Verify published aggregate invariants without access to the source documents."""

import hashlib
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent
RESULTS = HERE.parents[2] / "review/records/bridge/results"


def read(name):
    return json.loads((RESULTS / (name + ".json")).read_bytes())


def require(condition, message):
    if not condition:
        raise ValueError(message)


def verify(inputs):
    for name, digest in inputs.items():
        if name == "root-bin":
            require(digest == read("stability")["binaries"]["records"], "records binary")
        else:
            f = HERE / name
            if not f.is_file():
                f = HERE.parent / "forensics" / name
            require(f.name == name and hashlib.sha256(f.read_bytes()).hexdigest() == digest, name)


def check(label, panel):
    run = panel["run"]
    verify(run["inputs"])
    require(set(run["output_sets"]) == set(run["totals"]) == {"peer", "guarded", "bridge"}, label)
    for k in ("pages", "documents"):
        require(len({s[k] for s in run["totals"].values()}) == 1, label + " " + k)
    r = panel["retention"]
    require(r["retained"] + r["added"] == r["current"] == run["totals"]["bridge"]["figures"], label)
    require(r["retained"] + r["lost"] == r["prior"] == run["totals"]["guarded"]["figures"], label)
    require(r["documents"] == run["totals"]["guarded"]["documents"], label)


def main():
    current = {
        k: "last-" + k for k in ["safety", "counter", "issuers", "future", "external", "holdout"]
    }
    current.update(period="fresh-period", final="confirm-final", review="new-review")
    for k, n in current.items():
        panel = read(n)
        check(n, panel)
        queue = read("review-" + k)
        verify(queue["pins"])
        require(queue["source"] == panel["run"]["output_sets"]["bridge"], k + " queue source")
        if "arms" in panel:
            transition = read("paired-last-" + k)
            for arm, p in transition["against_bridge"].items():
                for group, key in (("all", "strict_exact"), ("negative", "negative_strict_exact")):
                    left = p[group]
                    require(
                        left["retained"] + left["lost"]
                        == left["prior"]
                        == panel["arms"][arm]["total"][key],
                        k,
                    )
                    require(
                        left["retained"] + left["gained"]
                        == left["current"]
                        == panel["arms"]["bridge"]["total"][key],
                        k,
                    )
            base = panel["arms"]["bridge"]["total"]
            require(queue["key_sha256"] == panel["arms"]["bridge"]["key_sha256"], k)
        else:
            base = panel["paired"]["arms"]["bridge"]["total"]
            require(queue["truth_sha256"] == panel["paired"]["truth_sha256"], k)
            for arm in panel["paired"]["arms"].values():
                t = arm["total"]
                require(
                    t["exact"] + t["wrong"] + t["multiple"] + t["unassigned"]
                    == t.get("targets", t.get("eligible")),
                    k,
                )
        require(
            base["emitted"] + queue["stats"].get("queued", 0) == queue["total"]["emitted"],
            k + " queue size",
        )
    for k in "audit signcheck signs blind confirmation bank treasury canada reserve".split():
        check(k, read("controls-" + k))
    for k, d in read("integrity-final").items():
        check(k, d)
    for v in read("invariant-final").values():
        require(v["prior"] == v["current"] == 648 and v["changed_documents"] == 0, "perturbations")
    for older, new in (
        ("prospect-future", "last-future"),
        ("prospect-holdout", "last-holdout"),
        ("real-counter", "last-counter"),
        ("real-external", "last-external"),
        ("reran-issuers", "last-issuers"),
        ("real-safety", "last-safety"),
    ):
        a, b = read(older)["run"], read(new)["run"]
        require(a["layout_set"] == b["layout_set"], older + " input")
        for arm in ("guarded", "peer"):
            require(a["output_sets"][arm] == b["output_sets"][arm], older + " " + arm)
    print(
        "Current reader digests, panel counts, prior transitions, layout sets and queue accounting agree."
    )


if __name__ == "__main__":
    main()
