#!/usr/bin/env python3
"""Fill the schemas of ExtractBench with the core's pointing and score the result.
usage: run.py LAYOUTS OUT [--half dev] [--names-only] [--per-doc]
--names-only removes every description, title and example, which leaves what a user types as a list of field names (and types)."""
import argparse, json, subprocess, sys
from pathlib import Path
HERE = Path(__file__).parent; sys.path.insert(0, str(HERE))
import split as sp
ap = argparse.ArgumentParser(); ap.add_argument("layouts"); ap.add_argument("out"); ap.add_argument("--half", default="dev")
ap.add_argument("--names-only", action="store_true"); ap.add_argument("--per-doc", action="store_true"); ap.add_argument("--only")
ap.add_argument("--bin", default=str(HERE.parent / "wt-schema/target/release/examples/pointing"))
a = ap.parse_args(); out = Path(a.out); (out / "schemas").mkdir(parents=True, exist_ok=True)
halves = json.load(open(HERE / "split.json"))

def strip(s):
    if isinstance(s, dict):
        # keys under "properties" are field names: keep them all, whatever they are called
        return {k: ({n: strip(x) for n, x in v.items()} if k in ("properties", "$defs", "definitions") else strip(v))
                for k, v in s.items() if k not in ("description", "title", "examples", "default")}
    return [strip(x) for x in s] if isinstance(s, list) else s

lines = []
for r in sp.load():
    if halves[r["id"]][1] != a.half or (a.only and a.only not in r["id"]): continue
    layout = Path(a.layouts) / (Path(r["pdf"]).stem + ".layout.json")
    if not layout.exists(): continue
    schema = json.loads(r["data_schema"]); n = r["id"].replace("/", "__")
    (out / "schemas" / f"{n}.json").write_text(json.dumps(strip(schema) if a.names_only else schema))
    lines.append(f"{layout}\t{out}/schemas/{n}.json\t{out}/{n}.json")
subprocess.run([a.bin], input="\n".join(lines) + "\n", text=True, check=True)
subprocess.run([str(HERE.parent / "bench/parsebench-code/.venv/bin/python"), str(HERE / "score.py"), str(out), "--half", a.half] + (["--per-doc"] if a.per_doc else []), check=True)
