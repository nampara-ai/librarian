#!/usr/bin/env python3
"""Score published ParseBench outputs of other engines on the dev half, all pages or scans only.
usage: rivals.py DATA OUT PART scans|native|all PIPELINE...

DATA holds pb1 (ParseBench) and pbr (ParseBench-results). Published outputs serve
to choose and to compare engines. They are never training data for the parser."""
import importlib.util, json, subprocess, sys
from pathlib import Path
import pymupdf
HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("f", HERE / "frontier.py"); fr = importlib.util.module_from_spec(spec); spec.loader.exec_module(fr)
data, out, part, kind, names = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), sys.argv[3], sys.argv[4], sys.argv[5:]
FILE = {"text_content": "text", "text_formatting": "text"}.get(part, part)
KINDS = out / "kinds.json"
out.mkdir(parents=True, exist_ok=True)
kinds = json.loads(KINDS.read_text()) if KINDS.exists() else {}
def scan(p):
    k = str(p)
    if k not in kinds:
        if p.suffix.lower() != ".pdf": kinds[k] = True
        else:
            page = pymupdf.open(p)[0]; area = abs(page.rect.width * page.rect.height) or 1
            cover = max([abs(r.width * r.height) / area for i in page.get_images() for r in page.get_image_rects(i[0])] or [0])
            kinds[k] = len(page.get_text("words")) < 30 or cover > 0.8
    return kinds[k]
class A: half = "dev"
A.data = data / "pb1"
pages, write = fr.cases(part, A)
pages = [(p, e) for p, e in pages if kind == "all" or scan(p) == (kind == "scans")]
KINDS.write_text(json.dumps(kinds))
want = {e for _, e in pages}
for name in names:
    run = out / name / part
    if not (run / "pages.json").exists():
        (run / "cases").mkdir(parents=True, exist_ok=True)
        if not (run / "cases/docs").exists(): write(run / "cases")
        got = set()
        src = data / f"pbr/results/{name}/{FILE}.jsonl"
        if not src.exists():
            print(f"{name}: publishes nothing for {part}"); continue
        for line in open(src):
            d = json.loads(line); e = d["request"]["example_id"]
            if e not in want: continue
            t = run / "results" / f"{e}.result.json"; t.parent.mkdir(parents=True, exist_ok=True); t.write_text(line); got.add(e)
        subprocess.run([str(Path(sys.executable).with_name("parse-bench")), "evaluation", "run", str(run / "results"), f"--test_cases_dir={run / 'cases'}",
            "--export_html=False", "--export_markdown=False", "--export_csv=False", "--export_rule_csv=False", "--max_workers=2", "--force=True", f"--group={part}"],
            stdout=open(run / "score.log", "w"), stderr=subprocess.STDOUT)
        rows = json.loads((run / "results/_evaluation_report.json").read_text())["per_example_results"]
        (run / "pages.json").write_text(json.dumps({r["test_id"]: {m["metric_name"]: m["value"] for m in r["metrics"]} for r in rows if r["test_id"] in got}))
    d = json.loads((run / "pages.json").read_text())
    print(f"{part:16} {kind:6} {name:28} pages {len(d)}/{len(want)}", "  ".join(f"{m} {sum((v.get(m) or 0) for v in d.values()) / max(len(want), 1):.4f}" for m in fr.FIRST[part] if any(m in v for v in d.values())), flush=True)
