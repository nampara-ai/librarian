#!/usr/bin/env python3
"""Deterministic CPU ParseBench v1 run. Keep dataset and outputs outside the repo.

Use the pinned v1 harness with scoretext.py from the finish-line review.
Never retain per-page holdout scores. A reference can supply identical local
Markdown for paired evaluation. Compare only across the same scoring setup.
"""
import argparse
import hashlib
import json
import math
import os
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor
from importlib.metadata import version
from pathlib import Path

sys.dont_write_bytecode = True
os.environ.update(LLAMACLOUD_BENCH_LLM_NORMALIZATION="off", HF_HUB_OFFLINE="1",
                  OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1", MKL_NUM_THREADS="1",
                  OMP_THREAD_LIMIT="1", BENCH_GRITS_PAIR_WORKERS="1")
SUITE = "review/evidence/06-finish-line/checks"
SCORER = "565cf06b5c89250e128308a3c10a682da076f2ae"
DATASET = "c09a5adbece6786e5c09eb7d9c012b22e83cadaa"
SCORE_SOURCE_SHA256 = "8ef05b0de760d0948336a360b4b14c13b4beebaf2e5c454dc0444dd409aec394"
PDF_SHA256 = {"table": "f293098a03815801bb5672cc4a90d6b7bdfc249359d93e34f5b7cf2ca14bde20",
              "text": "4e0712ae60b2148f089f114faff2a127d2a6cf17f930fcdba232476cae9bf4c4"}
LABEL_SHA256 = {"table": "66129fcc9e68ae0bf40e7d41f540002ceff9bedf46d6dafff2321ba2b7ab5231",
                "text_formatting": "4f00200322cfe0bb7199f7a0a85e04e9df3964e06882e3703faf40bb1103098d",
                "text_content": "cb16f70704fce569ee6f9ddff471735b17e3337d56e3958deaa4ebd6f93b5b37"}
GROUPS = {"table": ("grits_trm_composite", 503, 503),
          "text_formatting": ("semantic_formatting", 476, 456),
          "text_content": ("content_faithfulness", 506, 506)}
PROFILES = {"fast": (), "selective": ("--ocr=selective",),
            "structure": ("--ocr=selective", "--structure=all"),
            "standard": ("--ocr=standard", "--structure=all")}


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def write_new(path, data):
    with path.open("x") as f:
        json.dump(data, f, indent=2, allow_nan=False)
        f.write("\n")


def verify_assets(args, library, pdfium):
    lines = (args.repo / SUITE / "engines.sha256").read_text().splitlines()
    matched = {}
    for line in lines:
        value, rel = line.split(maxsplit=1)
        if rel == "./pdfium/lib/libpdfium.so":
            path = pdfium
        elif args.mode != "fast" and rel.startswith(("./det/", "./rec/", "./rec-", "./onnxruntime/")) and not rel.endswith(("manifest.json", ".txt", "LICENSE")):
            path = library / "engines" / rel
        else:
            continue
        if digest(path) != value:
            raise ValueError("Engine asset differs from review at " + rel)
        matched[rel] = value
    if len(matched) < (25 if args.mode != "fast" else 1):
        raise ValueError("Missing asset checks")
    if "--structure=all" in PROFILES[args.mode]:
        reviewed = json.loads((args.repo / "review/teacher-trial/pb/combined-structure-table-receipt.json").read_text())
        for engine in ("layout", "table-boxes", "table-decoder", "table-encoder"):
            rel = engine + "/model.onnx"
            matched[rel] = digest(library / "engines" / rel)
            if matched[rel] != reviewed["verified_assets"][rel]:
                raise ValueError("Model differs from review at " + rel)
    return matched


def selected(data, group):
    with (data / (group + ".jsonl")).open(encoding="utf-8") as f:
        for line in f:
            if line.strip():
                p = Path(json.loads(line)["pdf"])
                if p.is_absolute() or '..' in p.parts or p.suffix.lower() != ".pdf":
                    raise ValueError("Invalid dataset path")
                yield p, line


def inputs(data, group):
    paths = {path for path, _ in selected(data, group)}
    if len(paths) != len({p.stem.casefold() for p in paths}) or len(paths) != GROUPS[group][1]:
        raise ValueError(f"Unexpected inputs for {group}")
    return paths


def md_fingerprint(directory, pages):
    ids = {p.stem for p in pages}
    if {p.stem for p in directory.glob("*.md")} != ids:
        raise ValueError("Missing or extra Markdown files")
    h = hashlib.sha256()
    for stem in sorted(ids):
        h.update(stem.encode() + b"\0" + bytes.fromhex(digest(directory / (stem + ".md"))))
    return h.hexdigest()


def private_diagnostics(run, result):
    """A failed JSON-mode parser can emit all file errors on stdout."""
    for name, binary in (("private-errors.log", result.stderr),
                         ("private-status.jsonl", result.stdout)):
        fd = os.open(run / name, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
        with os.fdopen(fd, "wb") as log:
            log.write(binary)


def stage(src, dst):
    # Link creation and cleanup touch the original inode's ctime. A parallel
    # reader can legitimately reject that file as changed during parsing.
    shutil.copyfile(src, dst)
    return bytes.fromhex(digest(dst))


def checked_rows(result, incoming, pages):
    if result.returncode:
        raise ValueError(f"Parser exited with status {result.returncode}")
    rows = [json.loads(line) for line in result.stdout.splitlines() if line.strip()]
    sources = {incoming / page.name for page in pages}
    if len(rows) != len(pages) or {Path(row["source"]) for row in rows} != sources:
        raise ValueError("Parser reports differ from staged input set")
    if any("error" in r or r["note"] is not None or r["already_parsed"]
           or r["attempts"] < 1 for r in rows):
        raise ValueError("Parser reported a failed, degraded or reused result")
    return rows


def parse(args, pages):
    from dp_pair import account
    run = args.out
    binary, pdfium, library = args.binary.resolve(), args.pdfium.resolve(), args.library.resolve()
    binary_hash = digest(binary)
    assets = verify_assets(args, library, pdfium)
    run.mkdir(parents=True, exist_ok=False)
    (run / "no-tools").mkdir()
    input_hash = hashlib.sha256()
    with tempfile.TemporaryDirectory(dir=run) as temp:
        folder = Path(temp)
        incoming, output = folder / "pdfs", folder / "out"
        incoming.mkdir()
        for page in sorted(pages):
            src = args.data / page
            if not src.is_file():
                raise ValueError("Missing dataset PDF")
            input_hash.update(str(page).encode() + b"\0" + stage(src, incoming / page.name))
        if input_hash.hexdigest() != PDF_SHA256[args.part]:
            raise ValueError("Input PDFs differ from pinned dataset")
        flags = ["--create-output", "--words", "--furniture", "--json", "--jobs", str(args.jobs),
                 "--link-labels", *PROFILES[args.mode]]
        cmd = [binary, "--library", library, "parse", incoming, "-o", output,
               "--pdfium", pdfium, *flags]
        start = time.monotonic()
        result = subprocess.run(cmd, capture_output=True, env={**os.environ, "PATH": str(run / "no-tools")})
        wall = time.monotonic() - start
        try:
            rows = checked_rows(result, incoming, pages)
            h = md_fingerprint(output, pages)
            if digest(binary) != binary_hash:
                raise ValueError("Executable changed during run")
            if {f.name for f in output.glob("*.layout.json")} != {p.stem + ".layout.json" for p in pages}:
                raise ValueError("Incomplete layout export")
            accounting, _ = account(output)
            if accounting["failed_documents"] or accounting["words"] != sum(r["words"] for r in rows):
                raise ValueError("Layout accounting failed")
        except (ValueError, KeyError, TypeError, OSError):
            private_diagnostics(run, result)
            raise
        (run / "md").mkdir()
        for f in output.glob("*.md"):
            f.rename(run / "md" / f.name)
        receipt = dict(mode=args.mode, part=args.part, inputs=len(pages), jobs=args.jobs,
                       staging="independent copies", retried_files=sum(r["attempts"] > 1 for r in rows),
                       accounting=accounting, runner_sha256=digest(Path(__file__)),
                       logical_cpus=sorted(os.sched_getaffinity(0)), elapsed_s=wall,
                       flags=flags, input_sha256=input_hash.hexdigest(), verified_assets=assets,
                       tesseract="hidden", binary_sha256=binary_hash,
                       pdfium_sha256=digest(pdfium), markdown_sha256=h, dataset_revision=DATASET)
        for key in ["pages", "ocr_pages", "structure_pages", "words"]:
            receipt[key] = sum(row[key] for row in rows)
        if args.mode == "selective":
            archived = json.loads((args.repo / SUITE / "lab6/files.json").read_text())
            examples = [archived[f"pb-{split}-{args.part}"] for split in ("dev", "hold")]
            receipt["delta_from_archive"] = {k: receipt[k] - sum(x[field] for x in examples)
                                              for k, field in (("inputs", "files"), ("pages", "pages"),
                                                               ("words", "words"), ("ocr_pages", "ocr"))}
        print(args.mode, args.part, len(rows), "files,", receipt["ocr_pages"],
              "OCR pages,", round(wall, 2), "s", flush=True)
        write_new(run / "receipt.json", receipt)


def measurement(job):
    from scoretext import measure
    case, path, metric, candidate, reference = job
    def score(markdown):
        value = measure((case, path, markdown, False))[1].get(metric)
        if value is not None and not math.isfinite(value):
            raise ValueError("Non-finite score")
        return value
    return score(candidate), score(reference) if reference is not None else None


def evaluate(args, groups, pages):
    import parse_bench
    from parse_bench.test_cases.loader import load_test_cases
    from parsebench import half
    package = Path(parse_bench.__file__).resolve().parent
    fingerprint = hashlib.sha256()
    for src in sorted(package.rglob("*.py")):
        fingerprint.update(str(src.relative_to(package)).encode() + b"\0" + bytes.fromhex(digest(src)))
    if fingerprint.hexdigest() != SCORE_SOURCE_SHA256:
        raise ValueError("Use the pinned upstream ParseBench package")
    run = args.out
    receipt = json.loads((run / "receipt.json").read_text())
    if (receipt["mode"], receipt["part"]) != (args.mode, args.part):
        raise ValueError("Incompatible parser settings")
    if md_fingerprint(run / "md", pages) != receipt["markdown_sha256"]:
        raise ValueError("Candidate output has changed")
    if args.reference:
        previous = json.loads((args.reference / "receipt.json").read_text())
        if md_fingerprint(args.reference / "md", pages) != previous["markdown_sha256"]:
            raise ValueError("Reference output has changed")
        if not all(previous[k] == receipt[k] for k in ("input_sha256", "part", "pdfium_sha256", "dataset_revision")):
            raise ValueError("Input provenance differs")
        if args.cross_mode:
            if previous["binary_sha256"] != receipt["binary_sha256"] or previous["mode"] == receipt["mode"]:
                raise ValueError("Cross-mode reuse requires the same binary and different modes")
        elif not all(previous[k] == receipt[k] for k in ("mode", "verified_assets", "flags")):
            raise ValueError("Run settings differ")
    profile = {"fast":"recoverfast", "selective":"recover"}.get(receipt["mode"])
    archive = json.loads((args.repo / SUITE / "race-pb.json").read_text()).get(profile)
    if args.agentic:
        import public_pairs
        public, source = public_pairs.markdown(args.agentic, args.part, pages)
    for group in groups:
        metric, count, eligible = GROUPS[group]
        actual = inputs(args.data, group)
        metadata = dict(dataset_revision=DATASET, labels_sha256=digest(args.data / (group + ".jsonl")),
                        scorer_revision=SCORER, scorer_sha256=fingerprint.hexdigest(),
                        version=version("parse-bench"), python=platform.python_version(),
                        packages={k:version(k) for k in ["markdown2", "rapidfuzz", "numpy", "scipy",
                                                         "lxml", "beautifulsoup4", "Levenshtein"]},
                        harness_sha256=digest(args.repo / SUITE / "pbeval/scoretext.py"),
                        adapter_sha256=digest(args.repo / "tools/bench/parsebench.py"),
                        metric=metric, normalization="off")
        reference = None
        if args.reference:
            reference = json.loads((args.reference / (group + ".json")).read_text())
            if reference["scoring"] != metadata or reference["markdown_sha256"] != previous["markdown_sha256"]:
                raise ValueError("Incompatible reference receipts")
        record = dict(scoring=metadata, markdown_sha256=receipt["markdown_sha256"])
        if reference:
            record["reference_sha256"] = previous["markdown_sha256"]
            record["reference_mode"] = previous["mode"]
        if args.agentic:
            record["agentic"] = dict(source)
            paired = public_pairs.Pairs(group, metric)
        for split in ("dev", "hold"):
            paths = {p.stem: p for p in actual if half(p) == split}
            changed = paths
            if reference:
                changed = {k: p for k, p in paths.items()
                           if (run / "md" / (k + ".md")).read_bytes() != (args.reference / "md" / (k + ".md")).read_bytes()}
            old = reference[split] if reference else None
            total, n = (old["total"], old["n"]) if old else (0.0, 0)
            wins = losses = 0
            if changed:
                with tempfile.TemporaryDirectory(dir=run) as td:
                    folder = Path(td)
                    (folder / "docs").symlink_to(args.data / "docs", target_is_directory=True)
                    with (folder / (group + ".jsonl")).open("w") as f:
                        for path, line in selected(args.data, group):
                            if path.stem in changed:
                                f.write(line.rstrip("\n") + "\n")
                    cases = load_test_cases(folder)
                    if len(cases) != len(changed) or {tc.test_id.split("/")[-1] for tc in cases} != changed.keys():
                        raise ValueError("Rule and case counts differ")
                    def jobs(cases, changed, metric, reference):
                        for tc in cases:
                            key = tc.test_id.split("/")[-1]
                            md = key + ".md"
                            yield (tc, changed[key], metric, (run / "md" / md).read_text(),
                                   (args.reference / "md" / md).read_text() if reference else
                                   public[args.part + "/" + key] if args.agentic else None)
                    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
                        score = public_pairs.score if args.agentic else measurement
                        for values in pool.map(score, jobs(cases, changed, metric, reference), chunksize=1):
                            if args.agentic:
                                new, prev = paired.append(*values), None
                            else:
                                new, prev = values
                            delta = (new or 0) - (prev or 0)
                            total += delta
                            n += int(new is not None) - int(prev is not None)
                            if reference:
                                wins += int(delta > 1e-9)
                                losses += int(delta < -1e-9)
            record[split] = dict(inputs=len(paths), n=n, total=total, score=total / n, evaluated=len(changed))
            if reference:
                record[split].update(improved=wins, regressed=losses)
            print(receipt["mode"], group, split, "scored", n, "of", len(paths), "evaluated",
                  len(changed), "score", round(total/n, 8), flush=True)
        splits = [record[s] for s in ("dev", "hold")]
        record["full"] = {k: sum(x[k] for x in splits) for k in splits[0] if k != "score"}
        full = record["full"]
        if full["inputs"] != count or full["n"] != eligible:
            raise ValueError("Unexpected applicable metric count")
        full["score"] = full["total"] / full["n"]
        if args.agentic:
            stats = paired.report()
            check = stats["metrics"][metric]
            prior = json.loads((args.repo / "review/teacher-trial/agentic.json").read_text())
            if (check["n"] != eligible or abs(check["candidate"] - full["score"]) > 1e-10 or
                    abs(check["published"] - prior[group]["full"]["score"]) > 1e-10):
                raise ValueError("Paired rescore failed to reproduce totals")
            record["agentic"].update(stats)
        if archive:
            for s in ["dev", "hold", "full"]:
                record[s]["delta_from_archive"] = record[s]["score"] - archive[group][s]["score"]
        print(receipt["mode"], group, "full", full, flush=True)
        write_new(run / (group + ".json"), record)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--repo", type=Path, required=True)
    cli.add_argument("--data", type=Path, required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--part", choices=["table", "text"], required=True)
    cli.add_argument("--mode", choices=PROFILES, required=True)
    cli.add_argument("--binary", type=Path)
    cli.add_argument("--pdfium", type=Path)
    cli.add_argument("--library", type=Path)
    cli.add_argument("--jobs", type=int, default=2)
    cli.add_argument("--step", choices=["parse", "score", "both"], default="both")
    comparator = cli.add_mutually_exclusive_group()
    comparator.add_argument("--agentic", type=Path, help="Cache from score_published.py for a full paired rescore")
    comparator.add_argument("--reference", type=Path, help="Prior run with original Markdown and score receipts")
    cli.add_argument("--cross-mode", action="store_true",
                     help="Allow reuse across modes of the same executable and identical inputs")
    args = cli.parse_args()
    if args.jobs not in range(1, 5):
        cli.error("Use one to four jobs")
    if args.cross_mode and not args.reference:
        cli.error("--cross-mode requires --reference")
    args.data = args.data.resolve()
    args.repo = args.repo.resolve()
    args.out = args.out.resolve()
    sys.path[:0] = [str(args.repo / "tools/bench"), str(args.repo / SUITE / "pbeval")]
    groups = ["table"] if args.part == "table" else ["text_formatting", "text_content"]
    for group in groups:
        if digest(args.data / (group + ".jsonl")) != LABEL_SHA256[group]:
            raise ValueError("Incorrect version of labels")
    pages = set().union(*(inputs(args.data, group) for group in groups))
    if len(pages) != {"table": 503, "text": 507}[args.part]:
        raise ValueError("Unexpected unique PDF count")
    if args.step in ("parse", "both"):
        if not all([args.binary, args.pdfium, args.library]):
            cli.error("Parsing requires --binary, --pdfium and --library")
        parse(args, pages)
    if args.step in ("score", "both"):
        evaluate(args, groups, pages)


if __name__ == "__main__":
    main()
