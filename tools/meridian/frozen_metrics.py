"""Check submitted denominators and compare English crops after freezing readers.

Run python tools/meridian/frozen_metrics.py in the scoring environment
--dataset dataset BASELINE_DIR [CANDIDATE_DIR ...]. Supply directories produced
by openocr_score.py. --full requires all 35 tasks in every directory.

The script never writes item results. The first run is the paired baseline.
Use the benchmark's unchanged official scorer for primary metrics. Strict
accuracy is an additional diagnostic on the exact submitted JSON string.
"""

import argparse
import hashlib
import json
import math
import sys
from collections import Counter
from pathlib import Path
from statistics import fmean

sys.dont_write_bytecode = True
REVISION = "d1f1c6737b41e16e4cc7c97c3f5f90b636d17371"
CROP = "crop_recognition_en"
BENCH = "ocrbench_v2"
SOURCE = {
    "evaluation/ocrbench.py": "5ff5128f3799b965884c7c6a48bff351272247a649fca2f5614517c8fe1b182a",
    "evaluation/spotting_metric.py": "db9d508cd7803b6687a6c67f0d2108ec0b5dfec44870f0929d3d4d54d5bb2669",
    "evaluation/nses.py": "a626263672d848b20a7c06ee356834182cabb23ca1fa43d8dfdba78890a6a1f3",
    "evaluation/preparation/manifest.json": "9f3146458f5e5665326af87695a71b565c1de086af0da7a7f82099f3e34bc8db",
}
META = {
    "icdar_series": (2893, 5, "hmean", 2889, 192711),
    "cc_ocr": (4250, 23, "micro_f1", 4244, 101952),
    "ocrbench_v2": (2000, 7, "task_mean", 1600, 12152),
}


class AuditError(ValueError):
    """Messages contain aggregate metadata only."""


def check(condition, message):
    if not condition:
        raise AuditError(message)


def verified(path, digest):
    raw = path.read_bytes()
    check(hashlib.sha256(raw).hexdigest() == digest, "Dataset digest mismatch")
    return raw


def protocol(dataset):
    for name, digest in SOURCE.items():
        verified(dataset / name, digest)
    sys.path.insert(0, str(dataset / "evaluation"))
    import nses
    import ocrbench

    manifest = json.loads((dataset / "evaluation/preparation/manifest.json").read_bytes())
    tasks = {b: {t["subset"]: t["samples"] for t in spec["tasks"]} for b, spec in manifest.items()}
    spec = next(t for t in manifest[BENCH]["tasks"] if t["subset"] == CROP)
    path = dataset / "data/core_annotations/OCRBench-v2" / spec["annotations"]
    rows = json.loads(verified(path, spec["annotation_sha256"]))
    labels = {str(row["id"]): row for row in rows}
    check(len(labels) == len(rows) == 800, "Wrong reference count")
    check(
        sum(row.get("eval") == "case sensitive" for row in rows) == 84,
        "Wrong case flags",
    )
    return labels, tasks, ocrbench, nses


def audit_report(directory, task_counts, full):
    audit = json.loads((directory / "audit.json").read_bytes())
    report = json.loads((directory / "scores.json").read_bytes())
    scores = report["benchmarks"]
    check(report["scale_max"] == 100, "Wrong scale")
    check(scores.keys() == audit["benchmarks"].keys(), "Benchmark inventory mismatch")
    check(not full or scores.keys() == META.keys(), "Incomplete benchmark inventory")
    summary = {}
    for benchmark, row in scores.items():
        expected, task_count, metric, n_images, n_targets = META[benchmark]
        stats = audit["benchmarks"][benchmark]
        tasks = row["tasks"]
        n = sum(t["samples"] for t in tasks.values())
        check(row["primary_metric"] == metric, "Wrong primary metric")
        check(n == row["samples"] == stats["samples"], "Wrong submitted count")
        check(
            row["expected_samples"] == expected and row["complete"] == (n == expected),
            "Wrong denominator",
        )
        check(not full or row["complete"], "Incomplete benchmark")
        for name, task in tasks.items():
            check(
                task["expected_samples"] == task_counts[benchmark][name],
                "Wrong task denominator",
            )
            actual = audit["tasks"][f"{benchmark}/{name}"]
            check(task["samples"] == actual["samples"], "Wrong task count")
            check(task["samples"] <= task["expected_samples"], "Oversized task")
        if row["complete"]:
            check(len(tasks) == task_count, "Wrong number of tasks")
            check(
                row["nses_images"] == n_images and row["nses_targets"] == n_targets,
                "NSES denominator mismatch",
            )
        if benchmark == BENCH:
            aggregate = math.fsum(t["samples"] * t[metric] for t in tasks.values()) / n
        else:
            aggregate = fmean(t[metric] for t in tasks.values())
        check(
            math.isclose(aggregate, row[metric], rel_tol=0, abs_tol=1e-9),
            "Wrong metric aggregation",
        )
        summary[benchmark] = {
            "submitted": n,
            "expected": expected,
            "tasks": len(tasks),
            "complete": row["complete"],
            "missing_status": stats.get("status/missing", 0),
            "failed_status": stats.get("status/failed", 0),
            "marked_unread": stats.get("marked_unread", 0),
            "empty_reader_text": stats.get("empty_text", 0),
            "empty_task_response": stats["empty_regions"]
            if benchmark == "icdar_series"
            else stats["empty_prediction"],
            metric: row[metric],
            "nses": row["nses"],
        }
    crop = scores[BENCH]["tasks"][CROP]
    check(crop["samples"] == crop["expected_samples"] == 800, "Incomplete crop task")
    return audit, summary, crop


def read_frozen(directory, audit, labels):
    seen, answers, counts = set(), {}, Counter()
    digest = hashlib.sha256()
    with (directory / "predictions.jsonl").open("rb") as f:
        for line in f:
            digest.update(line)
            record = json.loads(line)
            key = record["benchmark_id"], str(record["sample_id"])
            check(key not in seen, "Duplicate prediction")
            seen.add(key)
            counts[key[0]] += 1
            if key[0] == BENCH and key[1] in labels:
                text = record["prediction"]
                check(isinstance(text, str), "Non-string crop response")
                answers[key[1]] = text
    check(len(seen) == audit["samples"], "Wrong audit count")
    check(
        dict(counts) == {b: r["samples"] for b, r in audit["benchmarks"].items()},
        "Wrong benchmark counts",
    )
    check(digest.hexdigest() == audit["predictions_sha256"], "Changed prediction file")
    check(answers.keys() == labels.keys(), "Missing crop IDs")
    return answers


def case_normalized(text, sensitive):
    text = text.strip().replace("\n", " ")
    return text if sensitive else text.lower()


def outcomes(labels, predictions, official, nses):
    rows = []
    for key, label in labels.items():
        prediction = predictions[key]
        alternatives = label["answers"]
        sensitive = label.get("eval") == "case sensitive"
        official_score = official.crop_score(prediction, alternatives, sensitive)
        nses_score, n = nses.page_score([alternatives], prediction, keep_space=True)
        check(n == 1, "Unexpected crop NSES count")
        strict = bool(prediction.strip()) and prediction in alternatives
        normalized = case_normalized(prediction, sensitive)
        exact = bool(normalized) and any(
            normalized == case_normalized(t, sensitive) for t in alternatives
        )
        check(not strict or exact, "Strict and normalized metrics disagree")
        check(not exact or official_score == 1, "Official scorer disagreement")
        rows.append(
            (
                sensitive,
                not prediction.strip(),
                strict,
                exact,
                official_score,
                nses_score,
            )
        )
    return rows


def summarize(rows):
    _, empty, strict, normalized, primary, nses = zip(*rows, strict=True)
    full = sum(s == 1 for s in primary)
    return {
        "n": len(rows),
        "blank": sum(empty),
        "strict_exact_count": sum(strict),
        "strict_exact_pct": 100 * fmean(strict),
        "whole_answer_official_normalization_pct": 100 * fmean(normalized),
        "official_task_mean": 100 * fmean(primary),
        "official_nses": 100 * fmean(nses),
        "exclusive_counts": {
            "strict_exact": sum(strict),
            "exact_after_case_or_whitespace_rule": sum(normalized) - sum(strict),
            "substring_only_full_credit": full - sum(normalized),
            "partial_credit": sum(0 < s < 1 for s in primary),
            "zero_credit": sum(s == 0 for s in primary),
        },
    }


def paired(baseline, candidate):
    diffs = {}
    for i, name in [(2, "strict_exact"), (4, "official_task_score")]:
        deltas = [new[i] - old[i] for old, new in zip(baseline, candidate, strict=True)]
        diffs[name] = {
            "up": sum(d > 0 for d in deltas),
            "down": sum(d < 0 for d in deltas),
            "equal": sum(d == 0 for d in deltas),
            "delta_points": 100 * fmean(deltas),
        }
    return diffs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument(
        "--full", action="store_true", help="Require all 9,143 IDs in each submission"
    )
    parser.add_argument("runs", type=Path, nargs="+")
    args = parser.parse_args()
    labels, tasks, official, nses = protocol(args.dataset)
    baseline = None
    result = {"revision": REVISION, "runs": []}
    for path in args.runs:
        audit, coverage, crop = audit_report(path, tasks, args.full)
        rows = outcomes(labels, read_frozen(path, audit, labels), official, nses)
        total = summarize(rows)
        check(
            abs(total["official_task_mean"] - crop["task_mean"]) < 1e-9,
            "Crop primary replay mismatch",
        )
        check(
            abs(total["official_nses"] - crop["nses"]) < 1e-9,
            "Crop NSES replay mismatch",
        )
        run = {
            "run": path.name,
            "predictions_sha256": audit["predictions_sha256"],
            "coverage": coverage,
            "english_crops": total,
            "case_sensitive": summarize([r for r in rows if r[0]]),
            "case_insensitive": summarize([r for r in rows if not r[0]]),
        }
        if baseline is None:
            baseline = rows
        else:
            run["paired_to_first"] = paired(baseline, rows)
        result["runs"].append(run)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    try:
        main()
    except AuditError as exc:
        raise SystemExit(f"Aggregate audit failed: {exc}") from None
    except (
        OSError,
        KeyError,
        ValueError,
        TypeError,
        AssertionError,
        IndexError,
    ) as exc:
        raise SystemExit(f"Aggregate audit failed: {type(exc).__name__}") from None
