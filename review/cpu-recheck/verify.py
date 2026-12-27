"""Verify the aggregate evidence, offline. Run with python3 -B verify.py."""
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from frozen_tools import measurement_digest

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parents[1] / "tools/bench/comparison"


def read(name):
    return json.loads((HERE / (name + ".json")).read_bytes())


def check(ok, message):
    if not ok:
        raise ValueError(message)


def accounting(values):
    check(values["failed_documents"] == values["unassigned_words"] == values["duplicated_words"] == 0,
          "Document or word accounting")
    check(values["chars_in"] == values["chars_out"] + values["hyphens_removed"], "Character totals")


def same(a, b):
    check(math.isclose(a, b, rel_tol=0, abs_tol=1e-10), "Score mismatch")


def main():
    builds = read("builds")
    binary = builds["guard"]["binary"]
    for tag, suffix in (("guard", "-guard"), ("baseline", "")):
        p = read("concurrency" + suffix)
        check(p["passed"] and p["binary_sha256"] == builds[tag]["binary"], tag)
        stress = p["stressed_links"]
        check(stress["same_bytes"] and stress["ctime_changes"] == p["files"] and
              stress["errors"]["source_changed"] == p["files"], tag)
        check(p["overlap_seconds"] > 0 and len(p["concurrent_copies"]) == 2, tag)
        for run in [p["quiet_links"], p["stressed_copies"], *p["concurrent_copies"]]:
            check(run["status"] == 0 and run["complete_accounting"] and
                  run["ocr_successes"] == p["files"] and
                  run["markdown_sha256"] == p["quiet_links"]["markdown_sha256"], tag)

    published = read("../teacher-trial/agentic")
    summary = {}
    for part, count in [("table", 503), ("text", 507)]:
        bound = read("limit-" + part)
        check(bound["binary_sha256"] == binary, part)
        ref = read(f"pb/guard-standard-{part}-receipt")
        for tag, modes in [("guard", ["fast", "selective", "structure", "standard"]), ("final", ["standard"])]:
            for mode in modes:
                path = f"pb/{tag}-{mode}-{part}-"
                receipt = read(path + "receipt")
                check(receipt["inputs"] == count and receipt["staging"] == "independent copies", path)
                check(receipt["binary_sha256"] == builds[tag]["binary"], path)
                check(receipt["runner_sha256"] == measurement_digest(TOOLS / "trial_parsebench.py"), path)
                check(receipt["input_sha256"] == ref["input_sha256"], path)
                check(0 < len(receipt["logical_cpus"]) <= 4, path)
                accounting(receipt["accounting"])
                check(receipt["accounting"]["words"] == receipt["words"], path)
                if mode in ("structure", "standard"):
                    check(receipt["verified_assets"] == ref["verified_assets"], path)
                for group, n in (("table", 503), ("text_formatting", 456), ("text_content", 506)):
                    if not group.startswith(part):
                        continue
                    result = read(path + group)
                    check(result["markdown_sha256"] == receipt["markdown_sha256"], path)
                    check(result["scoring"]["normalization"] == "off", path)
                    check(result["dev"]["n"] + result["hold"]["n"] == result["full"]["n"] == n, path)
                    same(result["full"]["score"], (result["dev"]["total"] + result["hold"]["total"]) / n)
                    if tag == "guard":
                        for split in ("dev", "hold", "full"):
                            stats = bound[group][split]
                            same(result[split]["score"], stats["measured"][mode])
                            check(stats["ideal_all"] + 1e-10 >= max(stats["measured"].values()), group)
                            check(stats["ideal_structure_pair"] <= stats["ideal_all"] + 1e-10, group)
                    if mode in ("standard", "structure"):
                        pairs = result["agentic"]
                        metric = pairs["metrics"][pairs["target"]]
                        check(pairs["wins"] + pairs["losses"] + pairs["ties"] == metric["n"] == n, group)
                        same(metric["candidate"], result["full"]["score"])
                        same(metric["published"], published[group]["full"]["score"])
                        same(metric["candidate"] - metric["published"], pairs["difference"])
                    summary.setdefault(tag + "-" + mode, {})[group] = round(result["full"]["score"] * 100, 4)
    for suffix, mode in (("fast", "fast"), ("standard", "all")):
        dp = read("dp-guard-" + suffix)
        check(dp["sha256"]["after"] == binary and len(dp["cpus"]) <= 4, suffix)
        check(dp["sha256"]["runner"] == measurement_digest(TOOLS / "dp_pair.py"), suffix)
        check(dp["inputs"] == read("dp-baseline-fast")["inputs"], suffix)
        run = dp["timing"][mode]["trials"][0]["after"]
        check(run["documents"] == 200 and run["process_exit"] == 0, suffix)
        accounting(run["accounting"])
        scores = dp["engines"]["after_" + mode]["scores"]
        for key, n in [("overall", 200), ("nid", 200), ("teds", 42), ("mhs", 107)]:
            dev, hold = scores["development"][key], scores["holdout"][key]
            check(dev["count"] + hold["count"] == scores["all"][key]["count"] == n, key)
            same((dev["mean"] * dev["count"] + hold["mean"] * hold["count"]) / n, scores["all"][key]["mean"])
    standard = read("dp-guard-standard")["timing"]["all"]["trials"][0]["after"]
    for name in ("retry-one", "retry-two"):
        extra = read(name)
        check(extra["inputs"] == 200 and extra["reference_match"] and extra["retries"] == 0, name)
        check(extra["markdown_sha256"] == standard["markdown_sha256"], name)
        accounting(extra["accounting"])
    for mode in ("fast", "standard"):
        base, current = (read(f"{tag}-public-{mode}") for tag in ("baseline", "guard"))
        check(base["labels_sha256"] == current["labels_sha256"], mode)
        check(sum(g["named_rows"] for g in current["groups"].values()) == 148, mode)
    check(read("baseline-transfer")["manifest_sha256"] == read("guard-transfer")["manifest_sha256"], "UDHR")
    check(read("ledger-baseline")["input_sha256"] == read("ledger-guard")["input_sha256"], "Ledgers")
    controls = read("controls-guard")
    check(set(controls) == {"0-notices-selective", "1-notices-selective", "0-scans-structure",
                            "1-scans-structure", "1-native-fast", "1-native-structure"}, "Controls")
    for key, control in controls.items():
        check(control["binary_sha256"] == binary and
              control["input_sha256"] == read("controls-baseline")[key]["input_sha256"], key)
    for key in ("mixed", "mixed-faded"):
        check(read("scripts-baseline")[key]["manifest_sha256"] == read("scripts-guard")[key]["manifest_sha256"], key)
    pair = read("external-pair-guard")
    for tag, side in (("baseline", "before"), ("guard", "after")):
        report = read("external-" + tag)
        check(report["scorer_sha256"] == measurement_digest(TOOLS / "score_somark.py"), side)
        check(report["after"] == pair[side] and report["manifest_sha256"] == pair["manifest_sha256"], side)
        check(report["receipt"]["binary_sha256"] == builds[tag]["binary"] and pair[side]["pages"] == 80, tag)
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
