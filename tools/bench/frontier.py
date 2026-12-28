#!/usr/bin/env python3
"""Score Librarian on every dimension of ParseBench 1 and ParseBench 2. The
collections are divided in two halves by source document, as in parsebench.py.
Run it with the Python of an environment that has parse-bench installed.

usage: frontier.py --librarian BIN --out DIR [--data PB1] [--data2 PB2]
                   [--half dev|hold|all] [--part NAME]... [-- PARSE OPTIONS]

Parts of ParseBench 1: table chart text_content text_formatting layout
Parts of ParseBench 2: text headings strikeout underline tables
  complex_table_headers financial_tables insurance_filing_tables dense_tables
  charts layout2 forms fillable_forms

Scores are kept in a cache by the content of each page's output (--cache), so
that only pages whose output changed are scored again. OUT/PART/pages.json holds
the scores of every page; look at single pages of the development half only.
"""
import argparse
import datetime
import hashlib
import html
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

FIRST = {
    "table": ("grits_trm_composite", "grits_con", "table_record_match"),
    "chart": ("rule_chart_data_point_pass_rate",),
    "text_content": ("content_faithfulness", "normalized_text_correctness", "normalized_order"),
    "text_formatting": ("semantic_formatting",),
    "layout": ("layout_element_rule_pass_rate", "layout_element_pass_rate"),
}
SECOND = {
    "text": ("text_next", "formatting_v2"),
    "headings": ("formatting_v2",),
    "strikeout": ("formatting_v2",),
    "underline": ("formatting_v2",),
    "tables": ("table_next",),
    "complex_table_headers": ("table_next",),
    "financial_tables": ("table_next",),
    "insurance_filing_tables": ("table_next",),
    "dense_tables": ("table_next",),
    "charts": ("chart_next",),
    "layout2": ("layout_grounding_pass_rate",),
    "forms": ("forms_v2",),
    "fillable_forms": ("forms_v2",),
}
VERSION = 1
LABELS = {
    "title": "Title",
    "heading": "Section-header",
    "paragraph": "Text",
    "list_item": "List-item",
    "table": "Table",
    "code": "Code",
    "caption": "Caption",
    "footnote": "Footnote",
    "picture": "Picture",
    "chart": "Picture",
    "formula": "Formula",
    "header": "Page-header",
    "footer": "Page-footer",
    "page_number": "Page-footer",
}


def document(path):
    name = re.sub(r"^(?:annotated|blank|filled)__", "", Path(path).stem.lower())
    return re.sub(r"(?:[\s_-]*(?:page|pg|p)[\s_-]*\d+)+(?:[\s_-].*)?$", "", name) or name


def half(path):
    return "dev" if int(hashlib.sha256(document(path).encode()).hexdigest(), 16) % 2 else "hold"


def grid(element):
    rows = {}
    for cell in element.get("cells", []):
        rows.setdefault(cell["row"], []).append(cell)
    out = ["<table>"]
    for row in sorted(rows):
        out.append("<tr>")
        for cell in sorted(rows[row], key=lambda c: c["col"]):
            tag = "th" if cell.get("header") else "td"
            span = "".join(f' {k}="{cell[k]}"' for k in ("rowspan", "colspan") if cell.get(k, 1) > 1)
            out.append(f"<{tag}{span}>{html.escape(cell['text'])}</{tag}>")
        out.append("</tr>")
    return "".join(out) + "</table>"


def boxes(layout):
    """The elements of a layout file as normalized layout pages."""
    pages = []
    for page in layout["document"]["pages"]:
        w, h = page["width"] or 1, page["height"] or 1
        items = []
        for e in layout["document"]["elements"]:
            label = LABELS.get(e["role"])
            if e["page"] != page["number"] or label is None:
                continue
            b = e["bbox"]
            # The label says where furniture stands: a number at the top of the page is a page header.
            if e["role"] == "page_number" and b["y"] + b["h"] / 2 < h / 2:
                label = "Page-header"
            box = {"x": b["x"] / w, "y": b["y"] / h, "w": b["w"] / w, "h": b["h"] / h, "confidence": 1.0, "label": label}
            table = e["role"] in ("table", "chart") and e.get("cells")
            items.append({"type": label, "md": e.get("text", ""), "html": grid(e) if table else "",
                          "value": e.get("text", ""), "bbox": box, "layout_segments": [box]})
        pages.append({"page_number": page["number"], "width": w, "height": h, "items": items})
    return pages


def result(example, source, markdown, layout):
    now = datetime.datetime.now().isoformat()
    head = {"example_id": example, "pipeline_name": "librarian"}
    return {
        "request": {"example_id": example, "source_file_path": str(source), "product_type": "parse"},
        "pipeline_name": "librarian",
        "product_type": "parse",
        "raw_output": {"pages": [{"blocks": []}], "output_format": "librarian"},
        "output": {"task_type": "parse", **head, "markdown": markdown,
                   "pages": [{"page_index": 0, "markdown": markdown}],
                   "layout_pages": boxes(layout) if layout else []},
        "started_at": now,
        "completed_at": now,
        "latency_in_ms": 0,
    }


def html_tables(markdown):
    """Pipe tables as HTML, read by the rules of GitHub's Markdown: the evaluator
    takes the inside of an HTML table as it stands, so a mark such as ~~5~~ or an
    escape such as \\$ has to be resolved here, as every reader of the file does."""
    from markdown_it import MarkdownIt

    reader = MarkdownIt("commonmark", {"html": True}).enable(["table", "strikethrough"])
    out, rows = [], []

    def flush():
        made = reader.render("\n".join(rows)).strip() if len(rows) > 1 else ""
        out.extend([made] if made.startswith("<table>") else rows)
        rows.clear()

    for line in markdown.split("\n"):
        if line.strip().startswith("|"):
            rows.append(line)
            continue
        flush()
        out.append(line)
    flush()
    return "\n".join(out)


def cases(part, args):
    """(source file, example id) of the part, and a function that writes its test cases."""
    if part in FIRST:
        lines = (args.data / f"{part}.jsonl").read_text(encoding="utf-8").splitlines(keepends=True)
        chosen = [x for x in lines if args.half in ("all", half(json.loads(x)["pdf"]))]
        paths = sorted({json.loads(x)["pdf"] for x in chosen})

        def write(folder):
            (folder / "docs").symlink_to(args.data / "docs")
            (folder / f"{part}.jsonl").write_text("".join(chosen), encoding="utf-8")

        return [(args.data / p, f"{Path(p).parts[1]}/{Path(p).stem}") for p in paths], write
    folder = {"layout2": "layout"}.get(part, part)
    found = [p for p in sorted((args.data2 / folder).iterdir())
             if p.suffix.lower() in (".pdf", ".png", ".jpg", ".jpeg") and (args.half in ("all", half(p)))]

    def write(target):
        (target / folder).mkdir()
        for p in found:
            for q in (p, p.with_name(p.stem + ".test.json")):
                (target / folder / q.name).symlink_to(q)

    return [(p, f"{folder}/{p.stem}") for p in found], write


def main():
    argv = sys.argv[1:]
    extra = argv[argv.index("--") + 1:] if "--" in argv else []
    argv = argv[:argv.index("--")] if "--" in argv else argv
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--librarian", type=Path, required=True)
    ap.add_argument("--data", type=Path)
    ap.add_argument("--data2", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--library", type=Path)
    ap.add_argument("--half", choices=["dev", "hold", "all"], default="dev")
    ap.add_argument("--part", action="append", choices=[*FIRST, *SECOND])
    ap.add_argument("--cache", type=Path, help="folder of kept scores (default: scorecache beside --out)")
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--parsed", type=Path, help="score the output of an earlier --out folder; parse nothing")
    args = ap.parse_args(argv)
    out = args.out.resolve()
    args.cache = (args.cache or out.parent / "scorecache").resolve()
    if out.exists() and any(out.iterdir()):
        raise SystemExit(f"error: {out} is not empty")
    for name in ("data", "data2"):
        if getattr(args, name):
            setattr(args, name, getattr(args, name).resolve())
    parts = args.part or [*(FIRST if args.data else []), *(SECOND if args.data2 else [])]
    totals = {}
    parsed = {}
    for part in parts:
        run = out / part
        for folder in ("cases", "sources", "results"):
            (run / folder).mkdir(parents=True)
        pages, write = cases(part, args)
        write(run / "cases")
        start = time.monotonic()
        key = {"text_formatting": "text_content"}.get(part, part)
        if args.parsed:
            made = args.parsed / key / "md"
            if not made.is_dir():
                raise SystemExit(f"error: {made} does not exist")
        elif key != part and key in parsed:
            made = parsed[key]
        else:
            for source, _ in pages:
                (run / "sources" / source.name).symlink_to(source)
            made = run / "md"
            command = [str(args.librarian), "--library", str(args.library or out / "workspace"), "parse",
                       str(run / "sources"), "-o", str(made), "--create-output", "--furniture", *extra]
            log = run / "parse.log"
            with open(log, "w") as f:
                code = subprocess.run(command, stdout=f, stderr=subprocess.STDOUT).returncode
            if code not in (0, 1, 2):
                raise SystemExit(f"error: the parser ended with {code}; see {log}")
            parsed[part] = made
        seconds = time.monotonic() - start
        missing = 0
        scores, keys = {}, {}
        for source, example in pages:
            stem = made / f"{source.stem}.md"
            if not stem.exists():
                stem = made / f"{source.name}.md"
            layout = stem.with_name(stem.name[:-3] + ".layout.json")
            missing += not stem.exists()
            markdown = html_tables(stem.read_text(encoding="utf-8")) if stem.exists() else ""
            data = json.loads(layout.read_text(encoding="utf-8")) if layout.exists() and "layout" in part else None
            record = result(example, source, markdown, data)
            content = json.dumps([VERSION, part, example, record["output"]], sort_keys=True)
            keys[example] = args.cache / part / f"{hashlib.sha256(content.encode()).hexdigest()}.json"
            if keys[example].exists():
                scores[example] = json.loads(keys[example].read_text())
                continue
            target = run / "results" / f"{example}.result.json"
            target.parent.mkdir(exist_ok=True)
            target.write_text(json.dumps(record), encoding="utf-8")
        fresh = [example for _, example in pages if example not in scores]
        failed = []
        if fresh:
            command = [str(Path(sys.executable).with_name("parse-bench")), "evaluation", "run", str(run / "results"),
                       f"--test_cases_dir={run / 'cases'}", "--export_html=False", "--export_markdown=False",
                       "--export_csv=False", "--export_rule_csv=False", f"--max_workers={args.workers}", "--force=True"]
            if part in FIRST:
                command.append(f"--group={part}")
            else:
                command += [f"--next={'layout' if part == 'layout2' else part}", "--next_only=True"]
            with open(run / "score.log", "w") as f:
                code = subprocess.run(command, stdout=f, stderr=subprocess.STDOUT).returncode
            report = run / "results" / "_evaluation_report.json"
            if code or not report.exists():
                print(f"{part:24} scoring failed; see {run / 'score.log'}", flush=True)
                continue
            waiting = set(fresh)
            for row in json.loads(report.read_text(encoding="utf-8"))["per_example_results"]:
                # The evaluator also lists the cases it got no result for, with zeros:
                # those pages came from the cache and must keep their scores.
                if row["test_id"] not in waiting:
                    continue
                waiting.discard(row["test_id"])
                values = {m["metric_name"]: m["value"] for m in row["metrics"]}
                scores[row["test_id"]] = values
                if not row["success"]:
                    failed.append(f"{row['test_id']}: {row['error']}")
                    continue
                keys[row["test_id"]].parent.mkdir(parents=True, exist_ok=True)
                partial = keys[row["test_id"]].with_suffix(f".{os.getpid()}")
                partial.write_text(json.dumps(values))
                partial.replace(keys[row["test_id"]])
        if fresh:
            failed += [f"{example}: no result from the evaluator" for example in sorted(waiting)]
        if failed:
            (run / "failed.txt").write_text("\n".join(failed))
            print(f"{part:24} {len(failed)} pages could not be scored, first: {failed[0][:200]}", flush=True)
        (run / "pages.json").write_text(json.dumps(scores, indent=1))
        wanted = FIRST.get(part) or SECOND[part]
        shown = {}
        for name in wanted:
            found = [values[name] for values in scores.values() if values.get(name) is not None]
            if found:
                shown[name] = sum(found) / len(found)
        totals[part] = {"pages": len(pages), "scored": len(scores), "missing": missing,
                        "seconds": round(seconds, 1), **shown}
        text = "  ".join(f"{k} {v:.4f}" for k, v in shown.items())
        if not text:
            text = f"no metric among {sorted({k for v in scores.values() for k in v})[:20]}"
        print(f"{part:24} {args.half:4} pages {len(pages):4} scored {len(scores):4} (fresh {len(fresh)}) "
              f"missing {missing:3} {seconds:7.1f}s  {text}", flush=True)
    (out / "totals.json").write_text(json.dumps(totals, indent=1))


if __name__ == "__main__":
    os.environ.setdefault("PYTHONWARNINGS", "ignore")
    main()
