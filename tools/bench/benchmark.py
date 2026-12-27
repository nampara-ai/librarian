#!/usr/bin/env python3
"""Compare Markdown from the same PDFs with one scorer. Inspect only aggregate holdout results."""

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import sys
import time
from pathlib import Path
from statistics import fmean

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run_guard as guard

HERE = Path(__file__).resolve().parent
METRICS = ("overall", "nid", "teds", "mhs")


def digest(path):
    with path.open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def fingerprint(files):
    pairs = [(p.name, digest(p)) for p in files]
    return hashlib.sha256(json.dumps(pairs).encode()).hexdigest()


def executable(path):
    found = shutil.which(str(path))
    if not found:
        guard.fail(f"cannot find executable {path}")
    return Path(found).absolute()


def arguments():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--librarian", required=True, type=Path, help="Librarian executable")
    ap.add_argument("--bench", required=True, type=Path, help="opendataloader-bench checkout")
    ap.add_argument("--out", required=True, type=Path, help="new or empty folder outside the inputs")
    ap.add_argument("--pdfium", type=Path, help="explicit PDFium library")
    ap.add_argument("--compare", action="append", default=[], metavar="NAME=DIR",
                    help="score a directory of saved Markdown with the same evaluator, repeatable")
    ap.add_argument("--studio-run", type=Path, metavar="OUT_DIR",
                    help="verify a successful Studio run and score md as studio and text as studio_text")
    ap.add_argument("--opendataloader-jar", type=Path,
                    help="run this trusted local OpenDataLoader CLI JAR with java on PATH")
    ap.add_argument("--upstream-evaluator", type=Path, metavar="FILE",
                    help="execute this trusted evaluator.py instead of the independent scorer")
    args = ap.parse_args()
    saved = {}
    if args.studio_run:
        saved.update(studio=args.studio_run / "md", studio_text=args.studio_run / "text")
    for item in args.compare:
        name, sep, folder = item.partition("=")
        if not sep or not folder or not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,31}", name):
            ap.error("--compare needs NAME=DIR with a short lowercase engine name")
        if name in {"librarian", "opendataloader"} or name in saved:
            ap.error(f"reserved or repeated engine name: {name}")
        saved[name] = Path(folder)
    return args, saved


def evaluate(truth, root, engine, upstream):
    folder = root / engine
    md = folder / "markdown"
    scores = folder / "evaluation.json"
    if upstream:
        guard.execute([sys.executable, "-B", "-E", "-s", upstream.absolute(),
                       "--ground-truth-dir", truth.absolute(), "--prediction-root", root,
                       "--engine", engine, "--log-level", "CRITICAL"])
    else:
        guard.execute([sys.executable, "-BI", HERE / "score.py", truth, md, "--json", scores])
    records = json.loads(scores.read_bytes())["documents"]
    documents = {}
    for record in records:
        key = record["document_id" if upstream else "id"]
        if key in documents or upstream and record["prediction_available"] is not True:
            guard.fail(f"{engine} has duplicate or unavailable predictions")
        row = record["scores"] if upstream else record
        for metric in METRICS:
            value = row[metric]
            if value is not None and (type(value) not in (int, float) or not math.isfinite(value)):
                guard.fail(f"{engine} returned an invalid {metric} score")
        documents[key] = row
    return documents


def summarize(documents):
    result = {}
    for split, parity in (("development", 1), ("holdout", 0), ("all", None)):
        rows = [v for k, v in documents.items() if parity is None or int(k) % 2 == parity]
        summary = {"documents": len(rows)}
        for key in METRICS:
            values = [r[key] for r in rows if r[key] is not None]
            summary[key] = {"mean": fmean(values) if values else None, "count": len(values)}
        result[split] = summary
    return result


def display(engines):
    for split in ("development", "holdout", "all"):
        print(f"\n{split}   " + "  ".join(METRICS))
        for name, run in engines.items():
            summary = run["scores"][split]
            fields = []
            for key in METRICS:
                value = summary[key]["mean"]
                fields.append(f"{value:.5f} ({summary[key]['count']})" if value is not None else "n/a")
            print(f"{name:32} " + "  ".join(fields))


def convert(command, sources, folder):
    started = time.monotonic()
    guard.parse(command, sources, folder)
    return {"source": "local", "seconds": time.monotonic() - started,
            "arguments": ["<path>" if isinstance(arg, Path) else arg for arg in command[1:]]}


def studio_report(folder, corpus):
    path = folder / "report.json"
    if path.is_symlink() or not path.is_file():
        guard.fail("expected a regular Studio report.json")
    run = json.loads(path.read_bytes())
    if not isinstance(run, dict) or run.get("status") != "ok" or run.get("pdfs") != corpus:
        guard.fail("expected a successful Studio run on this PDF corpus")
    # Copy only known settings and hashes, never arbitrary report strings or paths.
    ocr = run.get("ocr")
    reader = run.get("reader")
    if not ((ocr == "off" and reader is None and run.get("vision_helper_sha256") is None)
            or (ocr == "missing" and reader in ("vision", "vision-fast"))):
        guard.fail("invalid Studio OCR settings")
    result = {"ocr": ocr, "reader": reader, "standalone": run.get("standalone") is True}
    internal = run.get("sensitive_copy")
    if not isinstance(internal, bool):
        guard.fail("expected a Studio receipt with an explicit internal copy policy")
    result["sensitive_copy"] = internal
    sums = {"sensitive_documents": 0, "sensitive_pages": 0}
    for split, size in (("development", 100), ("holdout", 100), ("all", 200)):
        row = run.get(split)
        if (not isinstance(row, dict) or row.get("attempted") != size or row.get("saved") != size
                or not isinstance(row.get("totals"), dict)):
            guard.fail("incomplete Studio split")
        totals = row["totals"]
        docs, pages, total = (totals.get(k) for k in (*sums, "pages"))
        if (any(type(v) is not int for v in (docs, pages, total))
                or total < size or not 0 <= docs <= size or not docs <= pages <= total
                or bool(docs) != bool(pages) or (docs and not internal)):
            guard.fail("invalid Studio internal copy totals")
        for k in sums:
            if split != "all":
                sums[k] += totals[k]
            elif sums[k] != totals[k]:
                guard.fail("inconsistent Studio internal copy totals")
    result.update(sums)
    for key in ("markdown", "text", "librarian_sha256", "vision_helper_sha256", "pdfium_override_sha256"):
        value = run.get(key)
        if value is None and (key == "pdfium_override_sha256" or key == "vision_helper_sha256" and not reader):
            continue
        if not isinstance(value, str) or not re.fullmatch("[0-9a-f]{64}", value):
            guard.fail(f"missing or invalid Studio {key} digest")
        result[key] = value
    return result


def stage(files, folder, truth_ids=()):
    folder.mkdir(parents=True)
    for source in files:
        with source.open("rb") as src:
            info = os.fstat(src.fileno())
            if (info.st_dev, info.st_ino) in truth_ids:
                guard.fail("comparison Markdown aliases ground truth")
            with (folder / source.name).open("xb") as dest:
                shutil.copyfileobj(src, dest)


def main():
    args, saved = arguments()
    pdfs = args.bench / "pdfs"
    sources = guard.pdfs(pdfs)
    ids = {p.stem for p in sources}
    if not all(re.fullmatch("[0-9]{1,32}", key) for key in ids) or len({int(k) for k in ids}) != len(ids):
        guard.fail("expected one distinct numeric document ID per PDF")
    truth = args.bench / "ground-truth" / "markdown"
    references = guard.markdown(truth, sources)
    if not all(p.read_text(encoding="utf-8").strip() for p in references):
        guard.fail("empty reference Markdown")
    supplied = {name: guard.markdown(path, sources) for name, path in saved.items()}
    binary = executable(args.librarian)
    upstream = args.upstream_evaluator
    jar = args.opendataloader_jar
    inputs = {"librarian": binary, "evaluator": upstream or HERE / "score.py",
              "benchmark": Path(__file__).resolve(), "run_guard": HERE / "run_guard.py"}
    if args.pdfium:
        inputs["pdfium"] = args.pdfium
    if jar:
        inputs.update(jar=jar, java=executable("java"))
    report = {
        "pdfs": fingerprint(sources), "truth": fingerprint(references),
        "evaluator": "upstream" if upstream else "independent",
        "sha256": {k: digest(p) for k, p in inputs.items()},
        "python": sys.version.split()[0], "engines": {},
    }
    if args.studio_run:
        report["studio_run"] = studio_report(args.studio_run, report["pdfs"])
    out = guard.claim(args.out, args.bench, *saved.values(), *inputs.values(),
                      *([args.studio_run] if args.studio_run else []))
    root = out / "predictions"
    truth_ids = {(s.st_dev, s.st_ino) for s in map(Path.stat, references)}
    for name, files in supplied.items():
        stage(files, root / name / "markdown", truth_ids)
    if args.studio_run:
        for name, key in (("studio", "markdown"), ("studio_text", "text")):
            staged = guard.markdown(root / name / "markdown", sources)
            if fingerprint(staged) != report["studio_run"][key]:
                guard.fail(f"staged {name} predictions do not match the Studio report")

    md = out / "md"
    command = [binary, "--library", out / "workspace", "parse", pdfs, "-o", md,
               "--create-output", "--plain", "--furniture", "--words"]
    if args.pdfium:
        command.extend(["--pdfium", args.pdfium])
    engines = report["engines"]
    engines["librarian"] = convert(command, sources, md)
    (out / "json").mkdir()
    for path in md.glob("*.layout.json"):
        path.rename(out / "json" / path.name)
    stage(guard.markdown(md, sources), root / "librarian" / "markdown")

    if jar:
        dest = root / "opendataloader" / "markdown"
        dest.parent.mkdir()
        java = [inputs["java"], "-Xmx512m", "-XX:+UseSerialGC", "-XX:ActiveProcessorCount=2",
                "-Djava.awt.headless=true", "-jar", jar, "--threads", "1", "--output-dir", dest,
                "--format", "markdown,json", "--table-method", "cluster", "--image-output", "off",
                "--quiet", pdfs]
        engines["opendataloader"] = convert(java, sources, dest)
    for name in supplied:
        engines[name] = {"source": "saved"}

    applicable = None
    for name, engine in engines.items():
        predictions = guard.markdown(root / name / "markdown", sources)
        for p in predictions:
            p.read_text(encoding="utf-8")
        engine["markdown"] = fingerprint(predictions)
        if args.studio_run and name in ("studio", "studio_text"):
            key = "markdown" if name == "studio" else "text"
            if engine["markdown"] != report["studio_run"][key]:
                guard.fail(f"staged {name} predictions changed before scoring")
        documents = evaluate(truth, root, name, upstream)
        if set(documents) != ids:
            guard.fail(f"incomplete or unexpected document IDs for {name}")
        coverage = {m: {k for k, row in documents.items() if row[m] is not None} for m in METRICS}
        if not coverage["overall"] or applicable is not None and applicable != coverage:
            guard.fail(f"inconsistent metric coverage for {name}")
        applicable = coverage
        engine["scores"] = summarize(documents)
    if any(digest(p) != report["sha256"][k] for k, p in inputs.items()):
        guard.fail("a converter, engine or scoring tool changed during the run")
    if (report["pdfs"] != fingerprint(guard.pdfs(pdfs))
            or report["truth"] != fingerprint(guard.markdown(truth, sources))):
        guard.fail("benchmark inputs changed during the run")
    shutil.copyfile(root / "librarian" / "evaluation.json", out / "scores.json")
    with (out / "report.json").open("x", encoding="utf-8") as file:
        json.dump(report, file, indent=2, allow_nan=False)
    studio = report.get("studio_run")
    if studio and studio["sensitive_copy"]:
        print(f"Studio internal working copies enabled for the public benchmark. "
              f"{studio['sensitive_documents']} documents, {studio['sensitive_pages']} sensitive pages.")
    display(engines)
    print(f"\nRun receipt: {out / 'report.json'}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, TypeError) as error:
        guard.fail(f"cannot complete benchmark: {error}")
