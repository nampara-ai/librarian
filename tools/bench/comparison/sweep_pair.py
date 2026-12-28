"""Pair native Fast stress tests by input in private per-job workers on Linux.

Run after sweep.py. Each worker waits for both builds in alternating order on
a single PDF before moving on. Sum child process CPU, end-to-end wall and
reported parse time separately. Aggregate only, with no source names or text.
"""

import argparse
import hashlib
import json
import os
import resource
import statistics
import subprocess
import tempfile
import time
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

ARMS = ("before", "after")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def cpu():
    t = resource.getrusage(resource.RUSAGE_CHILDREN)
    return t.ru_utime + t.ru_stime


def execute(path, cmd):
    start_cpu = cpu()
    start = time.monotonic()
    proc = subprocess.run([*cmd, str(path)], timeout=60, capture_output=True)
    elapsed = time.monotonic() - start
    used = cpu() - start_cpu
    error = proc.stderr.decode("utf-8", "replace")
    if proc.returncode < 0 or "reader was stopped" in error or "accounting" in error:
        raise ValueError("Unexpected worker result")
    if proc.returncode == 0:
        meta = json.loads(error.strip().splitlines()[-1])
        pages = meta["pages"]
        parser = meta["timing_ms"]["total"] / 1000
        status = "parsed"
    else:
        pages, parser, status = 0, 0, "refused"
    return dict(status=status, pages=pages, wall=elapsed, cpu=used, parser=parser)


def trial(task):
    index, path, pin, commands = task
    order = ARMS if index % 2 == 0 else ARMS[::-1]
    if digest(path) != pin:
        raise ValueError("Input changed")
    result = {arm: execute(path, commands[arm]) for arm in order}
    if digest(path) != pin:
        raise ValueError("Input changed")
    return result


def summary(rows):
    both = [r for r in rows if all(r[a]["status"] == "parsed" for a in ARMS)]
    out = {
        "files": len(rows),
        "outcomes_before_after": Counter(
            r["before"]["status"] + "_" + r["after"]["status"] for r in rows
        ),
        "page_count_changed": sum(r["before"]["pages"] != r["after"]["pages"] for r in rows),
    }
    for arm in ARMS:
        data = {"pages": sum(r[arm]["pages"] for r in rows)}
        for metric in ("cpu", "wall", "parser"):
            vals = [r[arm][metric] for r in (both if metric == "parser" else rows)]
            data[metric + "_sum_s"] = round(sum(vals), 6)
            if vals:
                data[metric + "_median_s"] = round(statistics.median(vals), 6)
                data[metric + "_p95_s"] = round(sorted(vals)[(95 * len(vals) - 1) // 100], 6)
        out[arm] = data
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for tag in (*ARMS, "pdfium", "corpus"):
        parser.add_argument("--" + tag, type=Path, required=True)
    args = parser.parse_args()
    mask = sorted(os.sched_getaffinity(0))
    if len(mask) != 4:
        parser.error("Pin this process to four logical CPUs with taskset")
    os.umask(0o077)
    for k in ("OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS", "OMP_NUM_THREADS", "OMP_THREAD_LIMIT"):
        os.environ[k] = "1"
    inputs = sorted(
        (digest(p), p) for p in args.corpus.rglob("*") if p.is_file() and p.suffix.lower() == ".pdf"
    )
    if len(inputs) < 2:
        parser.error("Need two or more PDF files")
    programs = {k: getattr(args, k).resolve(strict=True) for k in (*ARMS, "pdfium")}
    pins = {k: digest(p) for k, p in programs.items()}
    with tempfile.TemporaryDirectory() as folder:
        commands = {
            a: [
                programs[a],
                "--library",
                str(Path(folder) / a),
                "parse",
                "--plain",
                "--pdfium",
                programs["pdfium"],
            ]
            for a in ARMS
        }
        tasks = ((i, p, pin, commands) for i, (pin, p) in enumerate(inputs))
        start = time.monotonic()
        with ProcessPoolExecutor(max_workers=4) as pool:
            rows = list(pool.map(trial, tasks))
        elapsed = time.monotonic() - start
    if any(digest(p) != pins[k] for k, p in programs.items()):
        raise ValueError("Program changed")
    print(
        json.dumps(
            dict(
                input_sha256=hashlib.sha256("".join(h for h, _ in inputs).encode()).hexdigest(),
                script_sha256=digest(Path(__file__)),
                programs_sha256=pins,
                cpus=mask,
                elapsed_s=round(elapsed, 6),
                all=summary(rows),
                before_first=summary(rows[::2]),
                after_first=summary(rows[1::2]),
            ),
            sort_keys=True,
            indent=2,
            allow_nan=False,
        )
    )


if __name__ == "__main__":
    main()
