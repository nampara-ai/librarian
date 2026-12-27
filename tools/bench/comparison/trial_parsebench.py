#!/usr/bin/env python3
"""Deterministic CPU ParseBench v1 run. Keep dataset and outputs outside the repo.

Use the pinned v1 harness with scoretext.py from the finish-line review.
Never retain per-page holdout scores. A reference can supply identical local
Markdown for paired evaluation. Compare only across the same scoring setup.
On Apple silicon, use a native Python and the workspace's engines/pdfium/lib/libpdfium.dylib.
Supply --pdfium-archive and, for OCR modes, --onnxruntime-archive from the pinned releases.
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

import trial_runtime as runtime

sys.dont_write_bytecode = True
os.environ.update(
    LLAMACLOUD_BENCH_LLM_NORMALIZATION="off",
    HF_HUB_OFFLINE="1",
    BENCH_GRITS_PAIR_WORKERS="1",
    **runtime.THREADS,
)
SUITE = runtime.SUITE
digest = runtime.digest
checked_rows = runtime.checked_rows
SCORER = "565cf06b5c89250e128308a3c10a682da076f2ae"
DATASET = "c09a5adbece6786e5c09eb7d9c012b22e83cadaa"
SCORE_SOURCE_SHA256 = "8ef05b0de760d0948336a360b4b14c13b4beebaf2e5c454dc0444dd409aec394"
PDF_SHA256 = {
    "table": "f293098a03815801bb5672cc4a90d6b7bdfc249359d93e34f5b7cf2ca14bde20",
    "text": "4e0712ae60b2148f089f114faff2a127d2a6cf17f930fcdba232476cae9bf4c4",
}
LABEL_SHA256 = {
    "table": "66129fcc9e68ae0bf40e7d41f540002ceff9bedf46d6dafff2321ba2b7ab5231",
    "text_formatting": "4f00200322cfe0bb7199f7a0a85e04e9df3964e06882e3703faf40bb1103098d",
    "text_content": "cb16f70704fce569ee6f9ddff471735b17e3337d56e3958deaa4ebd6f93b5b37",
}
GROUPS = {
    "table": ("grits_trm_composite", 503, 503),
    "text_formatting": ("semantic_formatting", 476, 456),
    "text_content": ("content_faithfulness", 506, 506),
}
PROFILES = {
    "fast": (),
    "selective": ("--ocr=selective",),
    "structure": ("--ocr=selective", "--structure=all"),
    "standard": ("--ocr=standard", "--structure=all"),
}


def write_new(path, data):
    # A stopped writer must not consume the final name with incomplete JSON.
    with tempfile.NamedTemporaryFile(mode="w", dir=path.parent) as f:
        json.dump(data, f, indent=2, allow_nan=False)
        f.write("\n")
        f.flush()
        os.link(f.name, path)


def publish_score(path, data):
    # A text run may already have completed one of the two scores. Recheck
    # it in full on restart and leave all existing results untouched.
    if path.is_symlink():
        raise ValueError(f"Unexpected score link at {path}")
    if path.exists():
        if json.loads(path.read_bytes()) != data:
            raise ValueError(f"Incompatible existing score at {path}")
    else:
        write_new(path, data)


def verify_assets(args, library, pdfium):
    return runtime.verify_assets(
        args,
        library,
        pdfium,
        ocr=args.mode != "fast",
        structure="--structure=all" in PROFILES[args.mode],
    )


def selected(data, group):
    with (data / (group + ".jsonl")).open(encoding="utf-8") as f:
        for line in f:
            if line.strip():
                p = Path(json.loads(line)["pdf"])
                if p.is_absolute() or ".." in p.parts or p.suffix.lower() != ".pdf":
                    raise ValueError("Invalid dataset path")
                yield p, line


def inputs(data, group):
    paths = {path for path, _ in selected(data, group)}
    if len(paths) != len({p.stem.casefold() for p in paths}) or len(paths) != GROUPS[group][1]:
        raise ValueError(f"Unexpected inputs for {group}")
    return paths


def md_fingerprint(directory, pages):
    ids = {p.stem for p in pages}
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError("Expected an ordinary Markdown directory")
    files = list(directory.glob("*.md"))
    if any(p.is_symlink() or not p.is_file() for p in files):
        raise ValueError("Expected regular Markdown files")
    if {p.stem for p in files} != ids:
        raise ValueError("Missing or extra Markdown files")
    return md_fingerprint_subset(directory, pages)


def md_fingerprint_subset(directory, pages):
    ids = {p.stem for p in pages}
    h = hashlib.sha256()
    for stem in sorted(ids):
        h.update(stem.encode() + b"\0" + bytes.fromhex(digest(directory / (stem + ".md"))))
    return h.hexdigest()


def private_diagnostics(run, result):
    """A failed JSON-mode parser can emit all file errors on stdout."""
    for name, binary in (
        ("private-errors.log", result.stderr),
        ("private-status.jsonl", result.stdout),
    ):
        with tempfile.NamedTemporaryFile(dir=run, prefix=name + "-", delete=False) as log:
            log.write(binary)


def stage(src, dst):
    # Link creation and cleanup touch the original inode's ctime. A parallel
    # reader can legitimately reject that file as changed during parsing.
    shutil.copyfile(src, dst)
    return bytes.fromhex(digest(dst))


def parse(args, pages):
    import dp_pair

    run = args.out
    binary, pdfium, library = args.binary.resolve(), args.pdfium.resolve(), args.library.resolve()
    sources = {
        "binary_sha256": binary,
        "runner_sha256": Path(__file__),
        "runtime_sha256": Path(runtime.__file__),
        "accounting_sha256": Path(dp_pair.__file__),
    }
    hashes = {key: digest(path) for key, path in sources.items()}
    assets = verify_assets(args, library, pdfium)
    flags = [
        "--create-output",
        "--words",
        "--furniture",
        "--json",
        "--jobs",
        str(args.jobs),
        "--link-labels",
        *PROFILES[args.mode],
    ]
    pdf_key = runtime.MAC_PDFIUM if runtime.MAC_PDFIUM in assets else runtime.LINUX_PDFIUM
    ordered = sorted(pages)
    fingerprints = {p: bytes.fromhex(digest(args.data / p)) for p in ordered}
    input_hash = hashlib.sha256()
    for p, value in fingerprints.items():
        input_hash.update(str(p).encode() + b"\0" + value)
    if input_hash.hexdigest() != PDF_SHA256[args.part]:
        raise ValueError("Input PDFs differ from pinned dataset")
    size = args.batch_size or len(ordered)
    manifest = dict(
        mode=args.mode,
        part=args.part,
        inputs=len(pages),
        jobs=args.jobs,
        staging="independent copies",
        platform=platform.system(),
        machine=platform.machine(),
        logical_cpus=runtime.affinity(),
        host_logical_cpus=os.cpu_count(),
        flags=flags,
        input_sha256=input_hash.hexdigest(),
        verified_assets=assets,
        tesseract="hidden",
        pdfium_sha256=assets[pdf_key],
        dataset_revision=DATASET,
        batch_size=size,
        **hashes,
    )
    if runtime.MAC_PDFIUM in assets:
        manifest["runtime_archives"] = {k: v for k, v in runtime.ARCHIVES.items() if k in assets}

    # A checkpoint is an independently checked batch, never a parser cache hit.
    # The manifest fixes the entire ordered input set before reading any checkpoint.
    batches = run / "batches"
    if args.resume:
        if (run / "receipt.json").exists():
            raise ValueError("Already parsed. Use --step score to score this run.")
        if not batches.is_dir() or batches.is_symlink():
            raise ValueError("Missing or invalid batch directory")
        if json.loads((run / "manifest.json").read_text()) != manifest:
            raise ValueError("Parser, host, batch size, settings or inputs changed")
    else:
        run.mkdir(parents=True, exist_ok=False)
        batches.mkdir()
        write_new(run / "manifest.json", manifest)

    def check_tools():
        if any(digest(path) != hashes[key] for key, path in sources.items()):
            raise ValueError("Executable or runner changed during run")
        if verify_assets(args, library, pdfium) != assets:
            raise ValueError("Engine assets changed during run")

    def compute(batch, dst):
        with tempfile.TemporaryDirectory(dir=run) as temp:
            folder = Path(temp)
            incoming, output = folder / "pdfs", folder / "out"
            incoming.mkdir()
            for p in batch:
                if stage(args.data / p, incoming / p.name) != fingerprints[p]:
                    raise ValueError("Changed PDF during staging")
            cmd = [
                binary,
                "--library",
                library,
                "parse",
                incoming,
                "-o",
                output,
                "--pdfium",
                pdfium,
                *flags,
            ]
            env = runtime.parser_env(folder, folder / "no-tools")
            start = time.monotonic()
            # Local, operator-supplied CLI. Its bytes are checked at both boundaries.
            result = subprocess.run(cmd, capture_output=True, env=env, check=False)  # noqa: S603
            wall = time.monotonic() - start
            try:
                rows = checked_rows(result, incoming, batch)
                h = md_fingerprint(output, batch)
                check_tools()
                expected = {p.stem + ".layout.json" for p in batch}
                if {f.name for f in output.glob("*.layout.json")} != expected:
                    raise ValueError("Incomplete layout export")
                accounting, layout = dp_pair.account(output)
                if accounting["failed_documents"] or accounting["words"] != sum(
                    r["words"] for r in rows
                ):
                    raise ValueError("Layout accounting failed")
            except (ValueError, KeyError, TypeError, OSError):
                private_diagnostics(run, result)
                raise
            saved = folder / "checked"
            (saved / "md").mkdir(parents=True)
            for f in output.glob("*.md"):
                f.rename(saved / "md" / f.name)
            summary = dict(
                manifest_sha256=manifest_hash,
                inputs=len(rows),
                retried_files=sum(r["attempts"] > 1 for r in rows),
                accounting=accounting,
                elapsed_s=wall,
                markdown_sha256=h,
                layout_sha256=layout,
            )
            for key in ["pages", "ocr_pages", "structure_pages", "words"]:
                summary[key] = sum(row[key] for row in rows)
            write_new(saved / "summary.json", summary)
            (saved / "summary.sha256").write_text(digest(saved / "summary.json"))
            saved.rename(dst)

    manifest_hash = digest(run / "manifest.json")
    receipt = dict(manifest, accounting={}, batches=[], reused_batches=0)
    with tempfile.TemporaryDirectory(dir=run) as temp:
        md = Path(temp) / "md"
        md.mkdir()
        for start in range(0, len(ordered), size):
            batch = ordered[start : start + size]
            dst = batches / f"{start:06}"
            if not dst.exists():
                compute(batch, dst)
            elif args.resume and not dst.is_symlink():
                receipt["reused_batches"] += 1
            else:
                raise ValueError("Unexpected batch checkpoint")
            data = (dst / "summary.json").read_bytes()
            part_hash = hashlib.sha256(data).hexdigest()
            if (dst / "summary.sha256").read_text() != part_hash:
                raise ValueError("Changed batch summary")
            part = json.loads(data)
            if (
                part["manifest_sha256"] != manifest_hash
                or part["inputs"] != len(batch)
                or part["accounting"]["failed_documents"]
                or part["accounting"]["words"] != part["words"]
                or part["accounting"]["unassigned_words"]
                or part["accounting"]["duplicated_words"]
                or part["accounting"]["chars_in"]
                != part["accounting"]["chars_out"] + part["accounting"]["hyphens_removed"]
                or not (0 < part["elapsed_s"] < math.inf)
                or md_fingerprint(dst / "md", batch) != part["markdown_sha256"]
            ):
                raise ValueError("Batch checkpoint mismatch")
            for p in batch:
                name = p.stem + ".md"
                shutil.copyfile(dst / "md" / name, md / name)
            if md_fingerprint_subset(md, batch) != part["markdown_sha256"]:
                raise ValueError("Checkpoint changed while assembling Markdown")
            for k, v in part["accounting"].items():
                receipt["accounting"][k] = receipt["accounting"].get(k, 0) + v
            for k in [
                "pages",
                "ocr_pages",
                "structure_pages",
                "words",
                "retried_files",
                "elapsed_s",
            ]:
                receipt[k] = receipt.get(k, 0) + part[k]
            receipt["batches"].append(part_hash)
            print(args.mode, args.part, start + len(batch), "of", len(pages), flush=True)
        check_tools()
        if digest(run / "manifest.json") != manifest_hash:
            raise ValueError("Manifest changed during run")
        h = receipt["markdown_sha256"] = md_fingerprint(md, pages)
        if (run / "md").exists():
            if not args.resume or md_fingerprint(run / "md", pages) != h:
                raise ValueError("Conflicting Markdown output")
        else:
            md.rename(run / "md")
        if args.mode == "selective":
            archived = json.loads((args.repo / SUITE / "lab6/files.json").read_text())
            examples = [archived[f"pb-{split}-{args.part}"] for split in ("dev", "hold")]
            fields = (
                ("inputs", "files"),
                ("pages", "pages"),
                ("words", "words"),
                ("ocr_pages", "ocr"),
            )
            receipt["delta_from_archive"] = {
                k: receipt[k] - sum(x[field] for x in examples) for k, field in fields
            }
        print(
            args.mode,
            args.part,
            len(pages),
            "files,",
            receipt["ocr_pages"],
            "OCR pages,",
            round(receipt["elapsed_s"], 2),
            "s",
            flush=True,
        )
        final = Path(temp) / "receipt.json"
        write_new(final, receipt)
        os.link(final, run / "receipt.json")


def measurement(job):
    from scoretext import measure

    case, path, metric, candidate, reference = job

    def score(markdown):
        value = measure((case, path, markdown, False))[1].get(metric)
        if value is not None and not math.isfinite(value):
            raise ValueError("Non-finite score")
        return value

    return score(candidate), score(reference) if reference is not None else None


def verified_scorer(repo):
    import parse_bench

    runtime.verify_files(
        repo,
        {
            "tools/bench/parsebench.py": "fe07bd795eb3aca7d78863f2428e35c95b15010c0b538016c85dc5f8f71040e1",
            "tools/bench/run_guard.py": "6026e0a0e33898f4db177a03601fed79c72a9ea7404b8e236defdb867be52293",
            SUITE
            + "/pbeval/scoretext.py": "9d3bbe0fd6e300d96aa26fd423cddfb2a670e4281fd29a9d6c21c3209e17b69f",
        },
    )
    package = Path(parse_bench.__file__).resolve().parent
    fingerprint = hashlib.sha256()
    for src in sorted(package.rglob("*.py")):
        fingerprint.update(
            str(src.relative_to(package)).encode() + b"\0" + bytes.fromhex(digest(src))
        )
    if fingerprint.hexdigest() != SCORE_SOURCE_SHA256:
        raise ValueError("Use the pinned upstream ParseBench package")
    return fingerprint.hexdigest()


def validate_reference(reference, group, paths_by_split):
    _, count, eligible = GROUPS[group]
    sizes = {split: len(paths) for split, paths in paths_by_split.items()}
    sizes["full"] = count
    incremental = "reference_sha256" in reference
    counts = ("inputs", "n", "evaluated")
    if incremental:
        counts += ("improved", "regressed")
    for split, size in sizes.items():
        row = reference.get(split)
        if (
            not isinstance(row, dict)
            or any(type(row.get(k)) is not int or not 0 <= row[k] <= size for k in counts)
            or row["inputs"] != size
            or not row["n"]
            or (not incremental and row["evaluated"] != size)
            or (incremental and row["improved"] + row["regressed"] > row["evaluated"])
        ):
            raise ValueError(f"Invalid reference counts for {group} {split}")
        # Receipts store the unrounded quotient. Only terminal output is rounded.
        total, score = row.get("total"), row.get("score")
        if (
            any(type(v) not in (int, float) or not math.isfinite(v) for v in (total, score))
            or not 0 <= total <= row["n"]
            or score != total / row["n"]
        ):
            raise ValueError(f"Invalid reference score for {group} {split}")

    # Formatting has fewer applicable scores than inputs. Coverage is pinned per group.
    full = reference["full"]
    if full["n"] != eligible or any(
        full[k] != reference["dev"][k] + reference["hold"][k] for k in (*counts, "total")
    ):
        raise ValueError(f"Inconsistent reference aggregate for {group}")


def evaluate(args, groups, pages):
    scorer_digest = verified_scorer(args.repo)
    from parse_bench.test_cases.loader import load_test_cases
    from parsebench import half

    run = args.out
    receipt = json.loads((run / "receipt.json").read_text())
    if (receipt["mode"], receipt["part"]) != (args.mode, args.part):
        raise ValueError("Incompatible parser settings")
    if (
        receipt["dataset_revision"] != DATASET
        or receipt["input_sha256"] != PDF_SHA256[args.part]
        or receipt["inputs"] != len(pages)
        or receipt["accounting"]["failed_documents"]
    ):
        raise ValueError("Incompatible dataset or failed parser accounting")
    if md_fingerprint(run / "md", pages) != receipt["markdown_sha256"]:
        raise ValueError("Candidate output has changed")
    if args.reference:
        previous = json.loads((args.reference / "receipt.json").read_text())
        if md_fingerprint(args.reference / "md", pages) != previous["markdown_sha256"]:
            raise ValueError("Reference output has changed")
        identity = ("input_sha256", "part", "pdfium_sha256", "dataset_revision")
        if not all(previous[k] == receipt[k] for k in identity):
            raise ValueError("Input provenance differs")
        if args.cross_mode:
            if (
                previous["binary_sha256"] != receipt["binary_sha256"]
                or previous["mode"] == receipt["mode"]
            ):
                raise ValueError("Cross-mode reuse requires the same binary and different modes")
        elif not all(previous[k] == receipt[k] for k in ("mode", "verified_assets", "flags")):
            raise ValueError("Run settings differ")
    profile = {"fast": "recoverfast", "selective": "recover"}.get(receipt["mode"])
    archive = json.loads((args.repo / SUITE / "race-pb.json").read_text()).get(profile)
    if args.agentic:
        import acquire_parsebench as acquire
        import public_pairs

        acquire.verify_documents(args.data, args.agentic, args.part, pages)
        public, source = public_pairs.markdown(args.agentic, args.part, pages)
        source.update(document_revision=acquire.DOCS, objects_sha256=acquire.OBJECTS[args.part])
    for group in groups:
        metric, count, eligible = GROUPS[group]
        actual = inputs(args.data, group)
        paths_by_split = {
            split: {p.stem: p for p in actual if half(p) == split} for split in ("dev", "hold")
        }
        metadata = dict(
            dataset_revision=DATASET,
            labels_sha256=digest(args.data / (group + ".jsonl")),
            scorer_revision=SCORER,
            scorer_sha256=scorer_digest,
            version=version("parse-bench"),
            python=platform.python_version(),
            packages={
                k: version(k)
                for k in [
                    "markdown2",
                    "rapidfuzz",
                    "numpy",
                    "scipy",
                    "lxml",
                    "beautifulsoup4",
                    "Levenshtein",
                ]
            },
            harness_sha256=digest(args.repo / SUITE / "pbeval/scoretext.py"),
            adapter_sha256=digest(args.repo / "tools/bench/parsebench.py"),
            metric=metric,
            normalization="off",
        )
        reference = None
        if args.reference:
            reference = json.loads((args.reference / (group + ".json")).read_text())
            if (
                not isinstance(reference, dict)
                or reference.get("scoring") != metadata
                or reference.get("markdown_sha256") != previous["markdown_sha256"]
            ):
                raise ValueError("Incompatible reference receipts")
            validate_reference(reference, group, paths_by_split)
        record = dict(scoring=metadata, markdown_sha256=receipt["markdown_sha256"])
        if reference:
            record["reference_sha256"] = previous["markdown_sha256"]
            record["reference_mode"] = previous["mode"]
        if args.agentic:
            record["agentic"] = dict(source)
            paired = public_pairs.Pairs(group, metric)
            by_split = {}
        for split, paths in paths_by_split.items():
            if args.agentic:
                subset = public_pairs.Pairs(group, metric)
            changed = paths
            if reference:
                changed = {
                    k: p
                    for k, p in paths.items()
                    if (run / "md" / (k + ".md")).read_bytes()
                    != (args.reference / "md" / (k + ".md")).read_bytes()
                }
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
                    case_ids = {tc.test_id.split("/")[-1] for tc in cases}
                    if len(cases) != len(changed) or case_ids != changed.keys():
                        raise ValueError("Rule and case counts differ")

                    def jobs(cases, changed, metric, reference):
                        for tc in cases:
                            key = tc.test_id.split("/")[-1]
                            md = key + ".md"
                            yield (
                                tc,
                                changed[key],
                                metric,
                                (run / "md" / md).read_text(),
                                (args.reference / "md" / md).read_text()
                                if reference
                                else public[args.part + "/" + key]
                                if args.agentic
                                else None,
                            )

                    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
                        score = public_pairs.score if args.agentic else measurement
                        tasks = jobs(cases, changed, metric, reference)
                        for values in pool.map(score, tasks, chunksize=1):
                            if args.agentic:
                                new, prev = paired.append(*values), None
                                subset.append(*values)
                            else:
                                new, prev = values
                            if reference and (new is None) != (prev is None):
                                raise ValueError(f"Asymmetric reference eligibility for {group} {split}")
                            if new is None:
                                continue
                            delta = new - (prev if prev is not None else 0)
                            total += delta
                            n += int(new is not None) - int(prev is not None)
                            if reference:
                                wins += int(delta > 1e-9)
                                losses += int(delta < -1e-9)
            record[split] = dict(
                inputs=len(paths),
                n=n,
                total=total,
                score=total / n,
                evaluated=len(changed),
            )
            if args.agentic:
                by_split[split] = subset.report()
            if reference:
                record[split].update(improved=wins, regressed=losses)
            print(
                receipt["mode"],
                group,
                split,
                "scored",
                n,
                "of",
                len(paths),
                "evaluated",
                len(changed),
                "score",
                round(total / n, 8),
                flush=True,
            )
        splits = [record[s] for s in ("dev", "hold")]
        record["full"] = {k: sum(x[k] for x in splits) for k in splits[0] if k != "score"}
        full = record["full"]
        if full["inputs"] != count or full["n"] != eligible:
            raise ValueError("Unexpected applicable metric count")
        full["score"] = full["total"] / full["n"]
        if args.agentic:
            stats = paired.report()
            source_path = "review/teacher-trial/agentic.json"
            runtime.verify_files(
                args.repo,
                {source_path: "81a048ce32d43f4a239b7f6dc2c72a5807a40f61fb8211d49e03a9193053dd1d"},
            )
            prior = json.loads((args.repo / source_path).read_text())[group]
            for split, result in {"full": stats, **by_split}.items():
                check = result["metrics"][metric]
                if (
                    check["n"] != record[split]["n"]
                    or check["n"] != prior[split]["n"]
                    or abs(check["candidate"] - record[split]["score"]) > 1e-10
                    or abs(check["published"] - prior[split]["score"]) > 1e-10
                ):
                    raise ValueError(f"Paired rescore failed to reproduce {split} totals")
            record["agentic"]["splits"] = by_split
            record["agentic"].update(stats)
        if archive:
            for s in ["dev", "hold", "full"]:
                record[s]["delta_from_archive"] = record[s]["score"] - archive[group][s]["score"]
        print(receipt["mode"], group, "full", full, flush=True)
        if md_fingerprint(run / "md", pages) != receipt["markdown_sha256"]:
            raise ValueError("Candidate changed during scoring")
        if (
            args.reference
            and md_fingerprint(args.reference / "md", pages) != previous["markdown_sha256"]
        ):
            raise ValueError("Reference changed during scoring")
        suffix = ".agentic.json" if args.agentic else ".json"
        publish_score(run / (group + suffix), record)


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
    runtime.add_archive_options(cli)
    cli.add_argument("--jobs", type=int, default=2)
    cli.add_argument(
        "--batch-size",
        type=int,
        default=0,
        help="PDFs per fresh process. Zero runs one invocation per part.",
    )
    cli.add_argument(
        "--resume",
        action="store_true",
        help="Resume verified batches after an interrupted parse with matching settings.",
    )
    cli.add_argument("--step", choices=["parse", "score", "both"], default="both")
    comparator = cli.add_mutually_exclusive_group()
    comparator.add_argument(
        "--agentic",
        type=Path,
        help="Cache from score_published.py for a full paired rescore in <group>.agentic.json",
    )
    comparator.add_argument(
        "--reference",
        type=Path,
        help="Prior run with original Markdown and score receipts",
    )
    cli.add_argument(
        "--cross-mode",
        action="store_true",
        help="Allow reuse across modes of the same executable and identical inputs",
    )
    args = cli.parse_args()
    os.umask(0o077)
    if args.jobs not in range(1, 5):
        cli.error("Use one to four jobs")
    if args.cross_mode and not args.reference:
        cli.error("--cross-mode requires --reference")
    if args.batch_size < 0 or args.batch_size > 507:
        cli.error("Use zero or one to 507 PDFs per batch")
    if args.step == "score" and (args.batch_size or args.resume):
        cli.error("Batching and resume apply to the parse step only")
    args.data = args.data.resolve()
    args.repo = args.repo.resolve()
    args.out = args.out.resolve()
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
        sys.path[:0] = [str(args.repo / "tools/bench"), str(args.repo / SUITE / "pbeval")]
        evaluate(args, groups, pages)


if __name__ == "__main__":
    main()
