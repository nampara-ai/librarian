#!/usr/bin/env python3
"""Cold process DP-Bench timing and scoring. Requires Linux, Python >=3.11 and tools/bench dependencies.

Example invocation from a scratch area with the pinned opendataloader-bench checkout
in ./bench and unmodified PDFium in ./engine/lib/libpdfium.so:
    python -B dp_pair.py --repo ../repo --library ../assets_trial/lib \
        --before /path/to/base --after /path/to/candidate --pairs 2 --out /new/folder
Drop --before for a single build. Use --modes all or --modes careful --llama-server /path/to/llama-server
to test structure on top of selective OCR. --reference-only checks the frozen data and scorer.
Temporary predictions stay outside the report. Aggregate results are retained.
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

BENCH = "7af1d8f4d0c09f51ea1a5c6ba5f66e993286d109"
FROZEN = {
    "pdfs": "2bfcd9dc7438598686530ab99d1a619111342f713915e55a20587221f4d4ef1e",
    "truth": "38d7a0aae087998046d4f1739bd96a1f9e2342055a8861771214eb77b9cac8ac",
    "nutrient": "8fb329a73b95f9643f0b3f23e8e54452bfcefdeb1be2d22d91ee643a057e5371",
    "evaluation": "e03a9666a6502e0b8fc5bd4b9ef8b00cddcd07e98ff08c90ddb3131450d14219",
}
PDFIUM = "7670b3c597b02dfa3f98b23b49c3bb52536312f1ea686b739321731b6011f5a9"
THREADS = dict(
    OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1", OMP_THREAD_LIMIT="1", MKL_NUM_THREADS="1"
)
MODES = {
    "fast": [],
    "selective": ["--ocr=selective"],
    "all": ["--ocr=selective", "--structure=all"],
    "careful": ["--ocr=selective", "--structure=careful"],
}


def prepare():
    p = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    for name, default in [
        ("repo", "../repo"),
        ("bench", "bench"),
        ("library", "../assets_trial/lib"),
        ("pdfium", "engine/lib/libpdfium.so"),
        ("llama-server", None),
        ("before", None),
        ("after", None),
    ]:
        p.add_argument("--" + name, type=Path, default=default)
    p.add_argument("--modes", nargs="+", default=["fast", "selective"], choices=MODES)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--pairs", type=int, default=1)
    p.add_argument("--reference-only", action="store_true")
    a = p.parse_args()
    if a.reference_only:
        if a.before or a.after:
            p.error("pass no binaries for --reference-only")
        a.modes = []
    if not a.reference_only and not a.after:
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
    files.update(bins)
    if bins:
        files["pdfium"] = a.pdfium
    if "careful" in a.modes:
        files["llama-server"] = a.llama_server
    groups = set()
    if any(m != "fast" for m in a.modes):
        groups.update(["det", "rec", "rec-quick", "onnxruntime"])
    if any(m in ("all", "careful") for m in a.modes):
        groups.update(["layout", "table-boxes", "table-encoder", "table-decoder"])
    if "careful" in a.modes:
        groups.add("vision")
    for name in sorted(groups):
        folder = a.library / "engines" / name
        if not folder.is_dir():
            raise ValueError(f"missing engine directory {name}")
        for path in sorted(folder.rglob("*")):
            if (
                path.is_file()
                and not path.is_symlink()
                and path.name not in ("manifest.json", "LICENSE", "ThirdPartyNotices.txt")
            ):
                files[str(path.relative_to(a.library))] = path
    return files


def host():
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
        unassigned_words=0, duplicated_words=0, chars_in=0, chars_out=0, hyphens_removed=0, words=0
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
        cmd = [
            binary,
            "--library",
            a.library,
            "parse",
            a.bench / "pdfs",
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
        env = dict(os.environ, PATH=str(Path(tmp) / "absent-tools"), **THREADS)
        before = host()
        start = resource.getrusage(resource.RUSAGE_CHILDREN)
        t = time.monotonic()
        run = subprocess.run(cmd, capture_output=True, env=env)
        elapsed = time.monotonic() - t
        stop = resource.getrusage(resource.RUSAGE_CHILDREN)
        after = host()
        cpu = stop.ru_utime + stop.ru_stime - start.ru_utime - start.ru_stime
        if run.returncode:
            raise RuntimeError(
                f"parser {mode} exited {run.returncode}, {len(run.stderr)} stderr bytes. Inspect separate smoke test."
            )
        rows = [json.loads(line) for line in run.stdout.splitlines() if line.strip()]
        if (
            len(rows) != len(docs)
            or {Path(r["source"]).resolve() for r in rows} != set(docs)
            or any(r.get("already_parsed") or r["pages"] != 1 for r in rows)
        ):
            raise ValueError("unexpected source set, cached input or multi-page input")
        files = bm.guard.markdown(export, docs)
        if {p.name for p in export.glob("*.layout.json")} != {
            p.stem + ".layout.json" for p in docs
        }:
            raise ValueError("unexpected layout set")
        accounting, layout_hash = account(export)
        if accounting["words"] != sum(r["words"] for r in rows):
            raise ValueError("word count mismatch")
        fingerprint = bm.fingerprint(files)
        if save:
            bm.stage(files, save, truth_ids)
            if fingerprint != bm.fingerprint(bm.guard.markdown(save, docs)):
                raise ValueError("staging mismatch")
        times = sorted(r["timing_ms"]["total"] for r in rows)
        routes = {Path(r["source"]).stem: (r["ocr_pages"], r["structure_pages"]) for r in rows}
        return dict(
            seconds=elapsed,
            cpu_seconds=cpu,
            documents=len(docs),
            before=before,
            after=after,
            process_exit=run.returncode,
            retries=sum(max(0, x.get("attempts", 1) - 1) for x in rows),
            notes=sum(bool(r.get("note")) for r in rows),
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
    rng = random.Random(20261226)  # noqa: S311 - Reproducible benchmark sampling.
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
            rng = random.Random(20261226)  # noqa: S311 - Reproducible benchmark sampling.
            vals = sorted(relative(rng.choices(pairs, k=len(pairs))) for _ in range(10000))
            out["descriptive_interval_95"] = [vals[249], vals[9749]]
    return out


def main():
    a = prepare()
    sys.path.insert(0, str(a.repo / "tools/bench"))
    import benchmark as bm

    cpus = sorted(os.sched_getaffinity(0))[:4]
    os.sched_setaffinity(0, cpus)
    bins = {k: getattr(a, k) for k in ["before", "after"] if getattr(a, k)}
    files = resources(a, bins)
    sha = {k: bm.digest(v) for k, v in files.items()}
    if bins and sha["pdfium"] != PDFIUM:
        raise ValueError("unexpected PDFium")
    docs, archive, truth_ids = frozen(bm, a.bench)
    out = bm.guard.claim(a.out, a.bench, *files.values(), *([a.library] if bins else []))
    report = dict(
        benchmark=BENCH,
        inputs=FROZEN,
        sha256=sha,
        cpus=cpus,
        jobs=a.jobs,
        env=THREADS,
        score_intervals="PDF-paired bootstrap on eligible IDs within each split and metric, 10000 replicates, seed 20261226",
        flags={
            k: MODES[k] + (["--llama-server", "<path>"] if k == "careful" else []) for k in a.modes
        },
        python=sys.version.split()[0],
        external_tools_on_path=False,
        machine=platform.machine(),
        platform=platform.system(),
        timing={},
        evaluator_packages={
            k: importlib.metadata.version(k)
            for k in ["rapidfuzz", "beautifulsoup4", "lxml", "apted"]
        },
        engines={},
        paired={},
    )
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        root = Path(tmp)
        truth = a.bench / "ground-truth/markdown"
        bm.stage(archive, root / "nutrient/markdown", truth_ids)
        baseline = bm.evaluate(truth, root, "nutrient", None)
        if set(baseline) != {p.stem for p in docs}:
            raise ValueError("reference ID mismatch")
        published = json.loads((a.bench / "prediction/nutrient/evaluation.json").read_bytes())[
            "metrics"
        ]["score"]
        measured = json.loads((root / "nutrient/evaluation.json").read_bytes())["mean"]
        delta = {m: v - published[m + "_mean"] for m, v in measured.items()}
        if len(delta) != 7 or max(map(abs, delta.values())) > 1e-12:
            raise ValueError("archived reference mismatch")
        report["engines"]["nutrient"] = dict(
            source="archived_markdown", published_delta=delta, scores=bm.summarize(baseline)
        )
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
                        or any(
                            pairs[0][key][k] != row[key][k]
                            for k in ["markdown_sha256", "layout_excluding_timing_sha256"]
                        )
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
                    scores=bm.summarize(data), markdown_sha256=pairs[0][key]["markdown_sha256"]
                )
                report["paired"][tag + "_minus_nutrient"] = changes(bm, baseline, data)
            if "before" in bins:
                report["paired"][mode + "_after_minus_before"] = changes(
                    bm, candidate["before"], candidate["after"]
                )
                report["timing"][mode]["identical"] = {
                    k: pairs[0]["before"][k] == pairs[0]["after"][k]
                    for k in ["markdown_sha256", "layout_excluding_timing_sha256"]
                }
                report["timing"][mode]["route_changes"] = sum(
                    v != routes["after"][k] for k, v in routes["before"].items()
                )
    if sha != {k: bm.digest(v) for k, v in resources(a, bins).items()}:
        raise ValueError("binary or evaluator changed")
    frozen(bm, a.bench)
    with (out / "report.json").open("x") as f:
        json.dump(report, f, indent=2, allow_nan=False)
        f.write("\n")
    bm.display(report["engines"])
    print(out / "report.json")


if __name__ == "__main__":
    main()
