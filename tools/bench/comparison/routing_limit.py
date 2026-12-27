"""Aggregate ceiling for routing among four frozen Librarian exports.

Uses reference labels to select scores independently for each metric. No page
choices, page scores, training data or combined predictions survive the run.
The result is an upper bound for whole-document routing on this sample.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import hashlib
import json
import math
from pathlib import Path
import sys
import tempfile

import trial_parsebench as trial


def one_case(job):
    case, path, metric, directories = job
    cache = {}
    scores = []
    for folder in directories:
        raw = (folder / "md" / (path.stem + ".md")).read_bytes()
        if raw not in cache:
            cache[raw], _ = trial.measurement((case, path, metric, raw.decode(), None))
        scores.append(cache[raw])
    if all(v is None for v in scores):
        return None
    if any(v is None or not math.isfinite(v) for v in scores):
        raise ValueError("Metric applicability changed between profiles")
    return scores


def read(path):
    return json.loads(path.read_bytes())


def evaluate(args, group, folders, receipts):
    from parse_bench.test_cases.loader import load_test_cases
    from parsebench import half
    metric, cases_n, eligible = trial.GROUPS[group]
    truth = trial.LABEL_SHA256[group]
    if trial.digest(args.data / (group + ".jsonl")) != truth:
        raise ValueError("Unexpected labels")
    records = [read(f / (group + ".json")) for f in folders]
    settings = records[0]["scoring"]
    if (settings["normalization"] != "off" or settings["metric"] != metric
            or settings["scorer_sha256"] != trial.SCORE_SOURCE_SHA256
            or settings["labels_sha256"] != truth
            or settings["adapter_sha256"] != trial.digest(args.repo / "tools/bench/parsebench.py")
            or settings["harness_sha256"] != trial.digest(args.repo / trial.SUITE / "pbeval/scoretext.py")):
        raise ValueError("Incompatible scoring revision")
    for receipt, rec in zip(receipts, records, strict=True):
        if rec["scoring"] != settings or rec["markdown_sha256"] != receipt["markdown_sha256"]:
            raise ValueError("Score and export differ")
    paths = {p.stem: p for p in trial.inputs(args.data, group)}
    with tempfile.TemporaryDirectory() as td:
        root = Path(td)
        (root / "docs").symlink_to(args.data / "docs", target_is_directory=True)
        with (root / (group + ".jsonl")).open("w") as labels:
            for _, line in trial.selected(args.data, group):
                labels.write(line.rstrip("\n") + "\n")
        cases = list(load_test_cases(root))
        keys = [c.test_id.split("/")[-1] for c in cases]
        if len(cases) != cases_n or set(keys) != set(paths):
            raise ValueError("Coverage differs from pinned set")
        jobs = ((c, paths[k], metric, folders) for c, k in zip(cases, keys, strict=True))
        with ProcessPoolExecutor(max_workers=args.jobs) as pool:
            scores = list(pool.map(one_case, jobs, chunksize=1))
    out = {}
    for split in ("dev", "hold", "full"):
        subset = [row for k, row in zip(keys, scores, strict=True)
                  if row and (split == "full" or half(paths[k]) == split)]
        n = len(subset)
        if split == "full" and n != eligible:
            raise ValueError("Unexpected number of eligible cases")
        means = {}
        for index, mode in enumerate(trial.PROFILES):
            actual = math.fsum(row[index] for row in subset) / n
            expected = records[index][split]
            if n != expected["n"] or abs(actual - expected["score"]) > 1e-10:
                raise ValueError("Failed to reproduce individual profile score")
            means[mode] = actual
        ceiling = math.fsum(max(row) for row in subset) / n
        structured = [i for i, key in enumerate(trial.PROFILES)
                      if "--structure=all" in trial.PROFILES[key]]
        pair = math.fsum(max(row[i] for i in structured) for row in subset) / n
        out[split] = dict(n=n, measured=means, ideal_structure_pair=pair,
                          ideal_all=ceiling, possible_gain=ceiling - max(means.values()))
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--data", type=Path, required=True)
    parser.add_argument("--prefix", type=Path, required=True, help="Example: results/guard")
    parser.add_argument("--part", choices=["table", "text"], required=True)
    parser.add_argument("--jobs", type=int, choices=range(1, 5), default=2)
    args = parser.parse_args()
    args.data = args.data.resolve()
    sys.path[:0] = [str(args.repo / "tools/bench"), str(args.repo / trial.SUITE / "pbeval")]
    import parse_bench
    package = Path(parse_bench.__file__).resolve().parent
    h = hashlib.sha256()
    for src in sorted(package.rglob("*.py")):
        h.update(str(src.relative_to(package)).encode() + b"\0" + bytes.fromhex(trial.digest(src)))
    if h.hexdigest() != trial.SCORE_SOURCE_SHA256:
        raise ValueError("Unexpected scorer")
    groups = [g for g in trial.GROUPS if g.startswith(args.part)]
    paths = set().union(*(trial.inputs(args.data, g) for g in groups))
    folders = [Path(f"{args.prefix}-{mode}-{args.part}") for mode in trial.PROFILES]
    receipts = [read(f / "receipt.json") for f in folders]
    for mode, directory, rec in zip(trial.PROFILES, folders, receipts, strict=True):
        if (rec["part"] != args.part or rec["mode"] != mode
                or rec["binary_sha256"] != receipts[0]["binary_sha256"]
                or rec["input_sha256"] != trial.PDF_SHA256[args.part]
                or rec["markdown_sha256"] != trial.md_fingerprint(directory / "md", paths)):
            raise ValueError("Different builds, inputs or exports")
    result = dict(warning="Label-dependent upper bounds. Only measured values are deployable.",
                  binary_sha256=receipts[0]["binary_sha256"])
    for group in groups:
        result[group] = evaluate(args, group, folders, receipts)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
