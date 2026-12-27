"""Verify aggregate receipts. No datasets or online dependencies required."""
import json
import math
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from frozen_tools import measurement_digest

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parents[1] / "tools" / "bench"


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def read(stem):
    return json.loads((HERE / (stem + ".json")).read_text())


def digest(p):
    return measurement_digest(p)


def verify_extra(dp):
    standard = read("dp-standard")
    interim = read("dp-recheck")
    stable = read("dp-stable")
    for suite in (standard, interim, stable):
        check(suite["inputs"] == dp["inputs"], "different DP inputs")
        check(suite["sha256"]["runner"] == dp["sha256"]["runner"], "changed DP runner")
    check(standard["sha256"]["after"] == interim["sha256"]["after"], "wrong Standard build")
    check(standard["flags"]["all"] == ["--ocr=standard", "--structure=all"], "Standard flags")
    run = standard["timing"]["all"]["trials"][0]["after"]
    check(run["documents"] == 200 and run["process_exit"] == 0, "incomplete Standard")
    a = run["accounting"]
    check(not any(a[k] for k in ("failed_documents", "unassigned_words", "duplicated_words")), "Standard")
    check(a["chars_in"] == a["chars_out"] + a["hyphens_removed"], "Standard accounting")
    for mode in ["fast", "selective"]:
        for suite in (interim, stable):
            check(suite["sha256"]["before"] == dp["sha256"]["after"], mode)
            for side in ("before", "after"):
                check(suite["engines"][side + "_" + mode] == dp["engines"]["after_" + mode], mode)
            for trial in suite["timing"][mode]["trials"]:
                for key in ("markdown_sha256", "layout_excluding_timing_sha256"):
                    check(trial["before"][key] == trial["after"][key], key)
        for part in ("text", "table"):
            suffix = "-" + mode + "-" + part + "-receipt"
            old, latest = read("pb/combined" + suffix), read("pb/stable" + suffix)
            check(latest["binary_sha256"] == stable["sha256"]["after"], mode + " stable")
            for key in ("inputs", "input_sha256", "markdown_sha256", "verified_assets", "flags"):
                check(old[key] == latest[key], key)
    for group, n, total in (("placement-final", 24, 168), ("blind-after", 48, 336),
                            ("replication", 72, 463)):
        rows = read(group)
        check(rows["correct"]["attempts"] == n, group)
        check(sum(x["attempts"] for x in rows.values()) == total, group)
        for x in rows.values():
            check(x.get("exact", 0) + x.get("declined", 0) == x["attempts"], group)
            check(not x.get("incorrect_adoptions", 0), group)
    merged = read("merged-result")
    check(merged["pages"] == 24 and merged["spans"] == 52 and not merged["incorrect_adoptions"], "spans")
    check(read("merged-manifest")["generator_sha256"] == digest(TOOLS / "merged_controls.py"), "generator")
    vision = read("teacher-replication")
    check(vision["replay"] and len(vision["reply_sha256"]) == vision["results"]["pages"] == 6, "teacher")
    for first, second, n in (("teacher-replication", "advisory", 6),
                             ("followup-previous", "advisory-followup", 4)):
        previous, current = read(first), read(second)
        check(previous["reply_sha256"] == current["reply_sha256"], "different vision replies")
        a = current["results"]
        check(a["native_exact"] == a["final_exact"] == previous["results"]["native_exact"]
              and a["hurt"] == a["helped"] == 0 and a["pages"] == n, "advisory changes")
    for results, paired, expected in (("exhibit-quality", "paired-exhibits", 48),
                                      ("replica-quality", "paired-replica", 72)):
        quality = read(results)
        for name, base, more in (("native", "native", "native_structure"), ("scan", "scans", "scan_structure")):
            pair = read(paired)[name]
            check(pair["pages"] == expected, paired)
            for side, mode in (("base", base), ("structure", more)):
                counts = quality[mode]["counts"]
                check(counts["pages"] == expected, results)
                check(counts["exact_grids"] == pair["both_exact"] + pair[side + "_only_exact"], results)
                stats = pair[side + "_numeric_error"]
                check(stats["flagged_wrong"] + stats["missed_wrong"] == counts["any_numeric_error"], mode)
                check(stats["flagged_wrong"] + stats["false_alert"] == pair["alerts"], mode)


def main():
    dp, structure, reference = read("dp-pair"), read("dp-structure"), read("agentic")
    check(dp["inputs"] == structure["inputs"], "different DP inputs")
    check(dp["sha256"]["after"] == structure["sha256"]["after"], "different candidate")
    check(dp["sha256"]["runner"] == digest(TOOLS / "comparison/dp_pair.py"), "DP runner")
    metrics = {"table": 503, "text_content": 506, "text_formatting": 456}
    comparisons = {}
    for name, suite, mode in [("fast", dp, "fast"), ("selective", dp, "selective"),
                              ("structure", structure, "all")]:
        engine = suite["engines"]["after_" + mode]
        current = comparisons[name] = {}
        for test in suite["timing"][mode]["trials"]:
            row = test["after"]
            check(row["process_exit"] == 0 and row["documents"] == 200, name)
            counts = row["accounting"]
            check(all(counts[k] == 0 for k in ("failed_documents", "unassigned_words",
                                               "duplicated_words")), name)
            check(counts["chars_in"] == counts["chars_out"] + counts["hyphens_removed"], name)
            if "before" in test:
                for key in ("markdown_sha256", "layout_excluding_timing_sha256"):
                    check(test["before"][key] == row[key], "DP regression " + name + key)
        for k, expected in [("overall", 200), ("nid", 200), ("teds", 42), ("mhs", 107)]:
            ours = engine["scores"]["all"][k]
            theirs = suite["engines"]["nutrient"]["scores"]["all"][k]
            check(ours["count"] == theirs["count"] == expected, k)
            current[k] = round((ours["mean"] - theirs["mean"]) * 100, 4)
        for group, applicable in metrics.items():
            part = "table" if group == "table" else "text"
            prefix = f"pb/combined-{name}-{part}-"
            receipt, scores = read(prefix+"receipt"), read(prefix+group)
            check(receipt["binary_sha256"] == dp["sha256"]["after"], prefix)
            check(receipt["markdown_sha256"] == scores["markdown_sha256"], group)
            check(scores["scoring"]["adapter_sha256"] == digest(TOOLS / "parsebench.py"), "adapter")
            check(scores["scoring"]["normalization"] == reference["normalization"] == "off", group)
            check(scores["scoring"]["dataset_revision"] == reference["label_revision"], group)
            check(scores["scoring"]["metric"] == reference[group]["metric"], group)
            check(reference[group]["full"]["n"] == scores["full"]["n"] == applicable, group)
            for s in ("dev", "hold"):
                check(scores[s]["n"] == reference[group][s]["n"], group)
            mean = (scores["hold"]["total"] + scores["dev"]["total"]) / applicable
            check(math.isclose(mean, scores["full"]["score"], abs_tol=1e-12, rel_tol=0), group)
            if name != "structure":
                base = read(f"pb/base-{name}-{part}-receipt")
                check(base["binary_sha256"] == dp["sha256"]["before"], name)
                check(receipt["input_sha256"] == base["input_sha256"], name)
                check(base["markdown_sha256"] == receipt["markdown_sha256"], name + group)
            current[group] = round((mean - reference[group]["full"]["score"]) * 100, 4)
    plan = (HERE / "PLAN.md").read_text()
    for item in (TOOLS / "table_student.py", TOOLS / "locked_exhibits.py",
                 TOOLS / "teacher_ledgers.py", HERE / "locked_exhibits.sha256"):
        check(digest(item) in plan, item.name)
    for path, value in read("teacher-run")["scripts"].items():
        check(digest(TOOLS / path) == value, path)
    student = digest(HERE / "student.json")
    check(read("student")["training"]["pages"] == 24, "missing training example")
    for group, expected in [("practice", 78), ("competition", 128), ("inventory", 16), ("exhibits", 48)]:
        results = read(group)
        check(results["model_sha256"] == student and results["counts"]["pages"] == expected, group)
    controls = read("placement-after")
    check(controls["correct"]["exact"] == 24, "lost correct proposals")
    check(sum(row["attempts"] for row in controls.values()) == 168, "incomplete stress cases")
    check(not any(row.get("incorrect_adoptions") for row in controls.values()), "unsafe proposals")
    failed = read("concurrent-failures")
    check(len(failed) == 3 and all(f["exit_status"] == 1 and not f["complete_receipt"]
                                   for f in failed), "failed attempts")
    check(failed[1]["binary_sha256"] == read("dp-stable")["sha256"]["after"], "candidate retry")
    for file in ("sweep-base", "sweep-combined", "sweep-stable"):
        words = " ".join((HERE / (file + ".txt")).read_text().split())
        for snippet in ("files 1530 pages 3102", "parsed 1475", "refused 55",
                        "supply an unlocked copy 32", "not a PDF 23"):
            check(snippet in words, file + " " + snippet)
    verify_extra(dp)
    print("All receipts consistent. Score differences in percentage points against archived DP and submitted PB Markdown")
    print(json.dumps(comparisons, indent=2))


if __name__ == "__main__":
    main()
