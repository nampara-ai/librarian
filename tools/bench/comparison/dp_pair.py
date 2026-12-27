#!/usr/bin/env python3
"""Cold process DP-Bench timing and scoring on Linux or Apple silicon with Python >=3.11.

Linux example with the pinned opendataloader-bench checkout in ./bench and unmodified
PDFium in ./engine/lib/libpdfium.so:
    python -B dp_pair.py --repo ../repo --library ../assets_trial/lib \
        --before /path/to/base --after /path/to/candidate --pairs 2 --out /new/folder
Drop --before for a single build. Both all and standard use all-page structure.
The former runs selective OCR, the latter standard OCR.
For --modes careful, supply a CPU-only --llama-server. --reference-only checks the frozen
data and scorer.
Temporary predictions stay outside the report. Aggregate results are retained.
On Apple silicon, use the workspace PDFium and supply --pdfium-archive and, for OCR,
--onnxruntime-archive. The review files and tools/bench come from --repo.
"""

import argparse
import hashlib
import importlib.metadata
import json
import math
import os
import platform
import random
import re
import resource
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import trial_runtime as runtime

BENCH = "7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109"
FROZEN = {
    "pdfs": "2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e",
    "truth": "38d7a0aae087998046d4f1739bd96a1f9e2342055a8861771214eb77b9cac8ac",
    "nutrient": "8fb329a73b95f9643f0b3f23e8e54452bfcefdeb1be2d22d91ee643a057e5371",
    "evaluation": "e03a9666a6502e0b8fc5bd4b9ef8b00cddcd07e98ff08c90ddb3131450d14219",
}
THREADS = runtime.THREADS
MODES = {
    "fast": [],
    "selective": ["--ocr=selective"],
    "all": ["--ocr=selective", "--structure=all"],
    "standard": ["--ocr=standard", "--structure=all"],
    "careful": ["--ocr=selective", "--structure=careful"],
}


def prepare():
    p = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    p.add_argument("--repo", type=Path, default="../repo")
    p.add_argument("--bench", type=Path, default="bench")
    p.add_argument("--library", type=Path, default="../assets_trial/lib")
    for name in ("pdfium", "llama-server", "before", "after"):
        p.add_argument("--" + name, type=Path)
    runtime.add_archive_options(p)
    p.add_argument("--modes", nargs="+", default=["fast", "selective"], choices=MODES)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--pairs", type=int, default=1)
    p.add_argument("--reference-only", action="store_true")
    a = p.parse_args()
    if a.pdfium is None:
        if platform.system() == "Darwin":
            a.pdfium = a.library / "engines" / runtime.MAC_PDFIUM
        else:
            a.pdfium = Path("engine/lib/libpdfium.so")
    if a.reference_only:
        if a.before or a.after:
            p.error("pass no binaries for --reference-only")
        a.modes = []
    elif not a.after:
        p.error("provide --after")
    if "careful" in a.modes and not a.llama_server:
        p.error("provide --llama-server")
    if len(set(a.modes)) != len(a.modes):
        p.error("duplicate mode")
    if a.jobs not in range(1, 5) or a.pairs < 1:
        p.error("use 1 to 4 workers and positive repeats")
    for k, v in vars(a).items():
        if isinstance(v, Path):
            setattr(a, k, v.resolve() if k != "out" else v.absolute())
    return a


def frozen(bm, b):
    docs = bm.guard.pdfs(b / "pdfs")
    truth = bm.guard.markdown(b / "ground-truth/markdown", docs)
    ref = bm.guard.markdown(b / "prediction/nutrient/markdown", docs)
    got = dict(
        pdfs=bm.fingerprint(docs),
        truth=bm.fingerprint(truth),
        nutrient=bm.fingerprint(ref),
        evaluation=bm.digest(b / "prediction/nutrient/evaluation.json"),
    )
    if got != FROZEN or len(docs) != 200:
        raise ValueError("DP-Bench assets differ from frozen run")
    return docs, ref, {(s.st_dev, s.st_ino) for s in map(Path.stat, truth)}


def resources(a, bins):
    tools = a.repo / "tools/bench"
    files = {n: tools / n for n in ["score.py", "benchmark.py", "run_guard.py"]}
    files["runner"] = Path(__file__)
    files["trial_runtime.py"] = Path(runtime.__file__)
    files.update(bins)
    if "careful" in a.modes:
        files["llama-server"] = a.llama_server
    if bins:
        files["pdfium"] = a.pdfium
    return files


def fingerprints(bm, a, files):
    sha = {k: bm.digest(v) for k, v in files.items()}
    if a.reference_only:
        return sha
    assets = runtime.verify_assets(
        a,
        a.library,
        a.pdfium,
        ocr=any(m != "fast" for m in a.modes),
        structure=any(m in ("all", "standard", "careful") for m in a.modes),
        careful="careful" in a.modes,
    )
    sha.update({str(Path("engines") / rel): value for rel, value in assets.items()})
    return sha


def host():
    cpu = platform.machine()
    mem = {}
    if platform.system() == "Linux":
        info = Path("/proc/meminfo").read_text().splitlines()
        mem = {
            line.split(":", 1)[0]: int(line.split()[1])
            for line in info
            if line.startswith(("MemTotal:", "MemAvailable:"))
        }
        cpu = next(
            (
                line.split(":", 1)[1].strip()
                for line in Path("/proc/cpuinfo").read_text().splitlines()
                if line.startswith("model name")
            ),
            None,
        )
    return dict(
        cpu=cpu,
        host_logical_cpus=os.cpu_count(),
        memory_kib=mem,
        load_average=os.getloadavg(),
        epoch_seconds=time.time(),
    )


def account(export):
    stable = hashlib.sha256()
    total = dict(
        unassigned_words=0,
        duplicated_words=0,
        chars_in=0,
        chars_out=0,
        hyphens_removed=0,
        words=0,
    )
    failures = 0
    for file in sorted(export.glob("*.layout.json")):
        raw = file.read_bytes()
        obj = json.loads(raw)
        stats = obj["document"]["stats"]
        failures += bool(
            stats["unassigned_words"]
            or stats["duplicated_words"]
            or stats["chars_out"] + stats["hyphens_removed"] != stats["chars_in"]
        )
        for k in total:
            total[k] += stats[k]
        # The serialized report contains one flat summary.timing_ms object.
        if not all(type(t) in (int, float) for t in obj["summary"]["timing_ms"].values()):
            raise ValueError("unexpected timing object")
        normalized, n = re.subn(rb'"timing_ms":\{[^{}]*\}', b'"timing_ms":{}', raw)
        if n != 1:
            raise ValueError("unexpected number of timing objects")
        stable.update(file.name.encode() + b"\0" + hashlib.sha256(normalized).digest())
    return dict(failed_documents=failures, **total), stable.hexdigest()


def timed(bm, a, binary, mode, docs, work, save, truth_ids):
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        export = Path(tmp) / "export"
        incoming = work / "pdfs"
        cmd = [
            binary,
            "--library",
            a.library,
            "parse",
            incoming,
            "--plain",
            "--furniture",
            "--words",
            "--jobs",
            str(a.jobs),
            "--create-output",
            "--pdfium",
            a.pdfium,
            "-o",
            export,
            "--json",
            *MODES[mode],
        ]
        if mode == "careful":
            cmd += ["--llama-server", a.llama_server]
        env = runtime.parser_env(Path(tmp), Path(tmp) / "absent-tools")
        before = host()
        start = resource.getrusage(resource.RUSAGE_CHILDREN)
        t = time.monotonic()
        # Both local executables are selected by the operator and fingerprinted.
        run = subprocess.run(cmd, capture_output=True, env=env, check=False)  # noqa: S603
        elapsed = time.monotonic() - t
        stop = resource.getrusage(resource.RUSAGE_CHILDREN)
        after = host()
        cpu = stop.ru_utime + stop.ru_stime - start.ru_utime - start.ru_stime
        if run.returncode:
            raise RuntimeError(
                f"Parser {mode} exited {run.returncode}, {len(run.stderr)} stderr bytes"
            )
        rows = runtime.checked_rows(run, incoming, docs)
        if any(r["pages"] != 1 for r in rows):
            raise ValueError("Expected single-page DP-Bench inputs")
        files = bm.guard.markdown(export, docs)
        expected = {p.stem + ".layout.json" for p in docs}
        if {p.name for p in export.glob("*.layout.json")} != expected:
            raise ValueError("Unexpected layout set")
        accounting, layout_hash = account(export)
        if accounting["failed_documents"] or accounting["words"] != sum(r["words"] for r in rows):
            raise ValueError("Layout accounting failed")
        fingerprint = bm.fingerprint(files)
        if save:
            bm.stage(files, save, truth_ids)
            if fingerprint != bm.fingerprint(bm.guard.markdown(save, docs)):
                raise ValueError("Staging mismatch")
        times = sorted(r["timing_ms"]["total"] for r in rows)
        routes = {Path(r["source"]).stem: (r["ocr_pages"], r["structure_pages"]) for r in rows}
        return dict(
            seconds=elapsed,
            cpu_seconds=cpu,
            documents=len(docs),
            before=before,
            after=after,
            process_exit=run.returncode,
            retries=sum(r["attempts"] - 1 for r in rows),
            notes=sum(r["note"] is not None for r in rows),
            accounting=accounting,
            layout_excluding_timing_sha256=layout_hash,
            pages=sum(r["pages"] for r in rows),
            words=sum(r["words"] for r in rows),
            ocr_pages=sum(r["ocr_pages"] for r in rows),
            structure_pages=sum(r["structure_pages"] for r in rows),
            stderr_bytes=len(run.stderr),
            parser_ms_p95=times[math.ceil(0.95 * len(times)) - 1],
            markdown_sha256=fingerprint,
        ), routes


def interval(values):
    # Independent paired resampling of eligible PDF IDs for each metric.
    # A descriptive interval on this set, not a population-level guarantee.
    if len(set(values)) == 1:
        return [values[0]] * 2
    rng = random.Random(20261226)  # noqa: S311 - repeatable paired bootstrap
    n = len(values)
    sample = sorted(sum(rng.choices(values, k=n)) / n for _ in range(10000))
    return [sample[249], sample[9749]]


def changes(bm, base, candidate):
    if set(base) != set(candidate):
        raise ValueError("document count mismatch")
    stats = {}
    for split, parity in [("development", 1), ("holdout", 0), ("all", None)]:
        stats[split] = {}
        for metric in bm.METRICS:
            deltas = []
            for k, r in base.items():
                if parity is not None and int(k) % 2 != parity:
                    continue
                x, y = r[metric], candidate[k][metric]
                if (x is None) != (y is None):
                    raise ValueError("inconsistent coverage")
                if x is not None:
                    deltas.append(y - x)
            stats[split][metric] = dict(
                mean_delta=statistics.fmean(deltas),
                count=len(deltas),
                paired_resample_95=interval(deltas),
                better=sum(d > 0 for d in deltas),
                equal=sum(d == 0 for d in deltas),
                worse=sum(d < 0 for d in deltas),
            )
    return stats


def compare_time(pairs):
    def median(rows, k):
        return statistics.median(r[k]["seconds"] for r in rows)

    def relative(rows):
        return median(rows, "after") / median(rows, "before") - 1.0

    out = dict(median_seconds={k: median(pairs, k) for k in pairs[0]}, trials=pairs)
    if "before" in pairs[0]:
        out["relative_change"] = relative(pairs)
        if len(pairs) >= 4:
            rng = random.Random(20261226)  # noqa: S311 - repeatable paired bootstrap
            vals = sorted(relative(rng.choices(pairs, k=len(pairs))) for _ in range(10000))
            out["descriptive_interval_95"] = [vals[249], vals[9749]]
    return out


def main():
    a = prepare()
    os.umask(0o077)
    runtime.verify_files(
        a.repo,
        {
            "tools/bench/benchmark.py": "425b436ed4c1a0beac38dd7e12999620ea7731aa2198b49be0f9716b5ed4f83b",
            "tools/bench/score.py": "d7b3688d004bc288e9d379325cf5435c1e594df2123b5f1c9e75535c66c1764d",
            "tools/bench/run_guard.py": "6026e0a0e33898f4db177a03601fed79c72a9ea7404b8e236defdb867be52293",
        },
    )
    sys.path.insert(0, str(a.repo / "tools/bench"))
    import benchmark as bm

    cpus = runtime.affinity(limit=4)
    bins = {k: getattr(a, k) for k in ["before", "after"] if getattr(a, k)}
    files = resources(a, bins)
    sha = fingerprints(bm, a, files)
    docs, archive, truth_ids = frozen(bm, a.bench)
    out = bm.guard.claim(a.out, a.bench, *files.values(), *([a.library] if bins else [])).resolve()
    report = dict(
        benchmark=BENCH,
        inputs=FROZEN,
        sha256=sha,
        cpus=cpus,
        jobs=a.jobs,
        env=THREADS,
        host_logical_cpus=os.cpu_count(),
        machine=platform.machine(),
        platform=platform.system(),
        score_intervals=(
            "PDF-paired bootstrap on eligible IDs within each split and metric, "
            "10000 replicates, seed 20261226"
        ),
        flags={
            k: MODES[k] + (["--llama-server", "<path>"] if k == "careful" else []) for k in a.modes
        },
        python=sys.version.split()[0],
        external_tools_on_path=False,
        timing={},
        evaluator_packages={
            k: importlib.metadata.version(k)
            for k in ["rapidfuzz", "beautifulsoup4", "lxml", "apted"]
        },
        engines={},
        paired={},
    )
    if bins and platform.system() == "Darwin":
        report["runtime_archives"] = {
            str(Path("engines") / name): pin
            for name, pin in runtime.ARCHIVES.items()
            if str(Path("engines") / name) in sha
        }
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        root = Path(tmp)
        if bins:
            # Independent inodes per invocation. Layout summaries include the source
            # path, so keep it stable across sequential pairs and outside the timer.
            bm.stage(docs, root / "pdfs")
            docs = bm.guard.pdfs(root / "pdfs")
            if bm.fingerprint(docs) != FROZEN["pdfs"]:
                raise ValueError("DP-Bench PDF staging mismatch")
            report["staging"] = "independent copies"
        truth = a.bench / "ground-truth/markdown"
        bm.stage(archive, root / "nutrient/markdown", truth_ids)
        baseline = bm.evaluate(truth, root, "nutrient", None)
        if set(baseline) != {p.stem for p in docs}:
            raise ValueError("reference ID mismatch")
        evaluation = a.bench / "prediction/nutrient/evaluation.json"
        published = json.loads(evaluation.read_bytes())["metrics"]["score"]
        measured = json.loads((root / "nutrient/evaluation.json").read_bytes())["mean"]
        delta = {m: v - published[m + "_mean"] for m, v in measured.items()}
        if len(delta) != 7 or max(map(abs, delta.values())) > 1e-12:
            raise ValueError("archived reference mismatch")
        report["engines"]["nutrient"] = dict(
            source="archived_markdown",
            published_delta=delta,
            scores=bm.summarize(baseline),
        )
        outputs = ("markdown_sha256", "layout_excluding_timing_sha256")
        for mode in a.modes:
            pairs = []
            routes = {}
            for i in range(a.pairs):
                row = {}
                for key in list(bins)[::-1] if i % 2 else list(bins):
                    tag = key + "_" + mode
                    save = root / tag / "markdown" if i == 0 else None
                    row[key], route = timed(bm, a, bins[key], mode, docs, root, save, truth_ids)
                    if i and (
                        routes[key] != route
                        or any(pairs[0][key][k] != row[key][k] for k in outputs)
                    ):
                        raise ValueError(f"unstable routes or Markdown for {tag}")
                    routes[key] = route
                    print(
                        tag,
                        i + 1,
                        "seconds",
                        round(row[key]["seconds"], 4),
                        "OCR",
                        row[key]["ocr_pages"],
                        "structure",
                        row[key]["structure_pages"],
                        file=sys.stderr,
                        flush=True,
                    )
                pairs.append(row)
            report["timing"][mode] = compare_time(pairs)
            candidate = {}
            for key in bins:
                tag = key + "_" + mode
                data = bm.evaluate(truth, root, tag, None)
                candidate[key] = data
                report["engines"][tag] = dict(
                    scores=bm.summarize(data),
                    markdown_sha256=pairs[0][key]["markdown_sha256"],
                )
                report["paired"][tag + "_minus_nutrient"] = changes(bm, baseline, data)
            if "before" in bins:
                report["paired"][mode + "_after_minus_before"] = changes(
                    bm,
                    candidate["before"],
                    candidate["after"],
                )
                report["timing"][mode]["identical"] = {
                    k: pairs[0]["before"][k] == pairs[0]["after"][k] for k in outputs
                }
                report["timing"][mode]["route_changes"] = sum(
                    v != routes["after"][k] for k, v in routes["before"].items()
                )
        if bins and bm.fingerprint(bm.guard.pdfs(root / "pdfs")) != FROZEN["pdfs"]:
            raise ValueError("Staged DP-Bench inputs changed")
    if sha != fingerprints(bm, a, resources(a, bins)):
        raise ValueError("Binary, engine or evaluator changed")
    frozen(bm, a.bench)
    with (out / "report.json").open("x") as f:
        json.dump(report, f, indent=2, allow_nan=False)
        f.write("\n")
    bm.display(report["engines"])
    print(out / "report.json")


if __name__ == "__main__":
    main()
