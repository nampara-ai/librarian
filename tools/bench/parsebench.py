#!/usr/bin/env python3
"""Score Librarian on ParseBench, with the collection divided in two halves by
source document so that pages of one document never fall in both. Run it with
the Python of an environment that has parse-bench installed.

usage: parsebench.py --librarian BIN --data DATASET --out DIR
                     [--half dev|hold|all] [--group table|text_content|text_formatting]...
                     [--pdfium LIB] [--library WORKSPACE] [--ocr[=selective|multilingual|careful]] [--link-labels]
                     [--structure routed|all|careful] [--llama-server PROGRAM]
"""
import argparse
import datetime
import hashlib
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import run_guard

GROUPS = {
    "table": ("grits_trm_composite", "grits_con", "table_record_match"),
    "text_content": ("content_faithfulness", "normalized_text_correctness", "normalized_order"),
    "text_formatting": ("semantic_formatting",),
}


def document(path):
    name = Path(path).stem.lower()
    return re.sub(r"(?:[\s_-]*(?:page|pg|p)[\s_-]*\d+)+(?:[\s_-].*)?$", "", name) or name


def half(path):
    return "dev" if int(hashlib.sha256(document(path).encode()).hexdigest(), 16) % 2 else "hold"


def html_tables(markdown):
    from parse_bench.inference.providers.parse.markitdown import MarkItDownProvider

    return MarkItDownProvider._convert_md_tables_to_html(markdown)


def result(page, pdf, markdown):
    now = datetime.datetime.now().isoformat()
    name = f"{page.parts[1]}/{page.stem}"
    head = {"example_id": name, "pipeline_name": "librarian"}
    return {
        "request": {"example_id": name, "source_file_path": str(pdf), "product_type": "parse"},
        "pipeline_name": "librarian",
        "product_type": "parse",
        "raw_output": {},
        "output": {"task_type": "parse", **head, "markdown": markdown,
                   "pages": [{"page_index": 0, "markdown": markdown}]},
        "started_at": now,
        "completed_at": now,
        "latency_in_ms": 0,
    }


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--librarian", required=True, type=Path)
    ap.add_argument("--data", required=True, type=Path, help="downloaded ParseBench dataset")
    ap.add_argument("--out", required=True, type=Path, help="new or empty directory outside the dataset")
    ap.add_argument("--half", choices=["dev", "hold", "all"], default="dev")
    ap.add_argument("--group", choices=sorted(GROUPS), action="append")
    ap.add_argument("--pdfium", type=Path)
    ap.add_argument("--library", type=Path)
    ap.add_argument("--ocr", nargs="?", const="standard", choices=["standard", "selective", "multilingual", "careful"])
    ap.add_argument("--link-labels", action="store_true")
    ap.add_argument("--structure", choices=["routed", "all", "careful"])
    ap.add_argument("--llama-server", type=Path, help="program that careful reading starts")
    args = ap.parse_args()
    data = args.data.resolve()
    out = run_guard.claim(args.out, data).resolve()
    base = [str(args.librarian), "--library", str(args.library or out / "workspace"), "parse"]
    options = ["--furniture"]
    if args.link_labels:
        options.append("--link-labels")
    if args.pdfium:
        options += ["--pdfium", str(args.pdfium)]
    if args.ocr:
        options.append(f"--ocr={args.ocr}")
    if args.llama_server:
        options += ["--llama-server", str(args.llama_server)]
    if args.structure:
        options.append(f"--structure={args.structure}")
    for group in args.group or sorted(GROUPS):
        lines = (data / f"{group}.jsonl").read_text(encoding="utf-8").splitlines(keepends=True)
        chosen = [line for line in lines if args.half in ("all", half(json.loads(line)["pdf"]))]
        pages = sorted({Path(json.loads(line)["pdf"]) for line in chosen})
        run = out / group
        for folder in ("cases", "pdfs", "results"):
            (run / folder).mkdir(parents=True)
        (run / "cases" / "docs").symlink_to(data / "docs")
        (run / "cases" / f"{group}.jsonl").write_text("".join(chosen), encoding="utf-8")
        for page in pages:
            (run / "pdfs" / page.name).symlink_to(data / page)
        run_guard.execute([*base, str(run / "pdfs"), "-o", str(run / "md"), "--create-output", *options])
        missing = 0
        for page in pages:
            written = run / "md" / f"{page.stem}.md"
            missing += not written.exists()
            markdown = html_tables(written.read_text(encoding="utf-8")) if written.exists() else ""
            target = run / "results" / page.parts[1] / f"{page.stem}.result.json"
            target.parent.mkdir(exist_ok=True)
            target.write_text(json.dumps(result(page, data / page, markdown)), encoding="utf-8")
        run_guard.execute([Path(sys.executable).with_name("parse-bench"), "evaluation", "run",
                           str(run / "results"), f"--test_cases_dir={run / 'cases'}", f"--group={group}",
                           "--export_html=False", "--force=True"])
        report = json.loads((run / "results" / "_evaluation_report.json").read_text(encoding="utf-8"))
        scores = report["aggregate_metrics"]
        shown = "  ".join(f"{name} {scores[f'avg_{name}']:.4f}" for name in GROUPS[group]
                          if f"avg_{name}" in scores)
        print(f"{group:16} {args.half:4} pages {len(pages):4} missing {missing}  {shown}", flush=True)


if __name__ == "__main__":
    main()
