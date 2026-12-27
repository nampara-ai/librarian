"""Private diagnostic for a recovered parser worker on the pinned DP inputs.

Instrument a fresh throwaway source tree only. Capture categorical fault
information and compare complete export hashes. Leave production code alone.
"""
import argparse
import json
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

import dp_pair


def instrument(root):
    crew = root / "crates/librarian-cli/src/parse_cmd/crew.rs"
    text = crew.read_text()
    anchor = "            match self.lost(held.item, fault, full) {"
    if text.count(anchor) != 1 or "retry-probe" in text:
        raise ValueError("Use a fresh copy of the guarded source tree")
    addition = '''            let class = if full { "memory-limit" }
                else if fault.starts_with("it made no progress") { "timeout" }
                else if fault.starts_with("a page took more") { "drawing-timeout" }
                else if fault.starts_with("it ended with") { "worker-exit" }
                else { "worker-error" };
            eprintln!("retry-probe {class} {status}");
'''
    crew.write_text(text.replace(anchor, addition + anchor))


def probe(args):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
    import benchmark
    records = json.loads(args.reference.read_bytes())
    expected = records["timing"]["all"]["trials"][0]["after"]
    docs = sorted(args.pdfs.glob("*.pdf"))
    if benchmark.fingerprint(docs) != records["inputs"]["pdfs"]:
        raise ValueError("Input mismatch")
    if b"retry-probe " not in args.binary.read_bytes():
        raise ValueError("Missing diagnostic")
    with tempfile.TemporaryDirectory() as td:
        export = Path(td) / "out"
        cmd = [args.binary.resolve(), "--library", args.library, "parse", args.pdfs,
               "--plain", "--furniture", "--words", "--jobs", str(records["jobs"]),
               "--create-output", "--pdfium", args.pdfium, "-o", export, "--json",
               "--ocr=standard", "--structure=all"]
        result = subprocess.run(cmd, env=dict(os.environ, PATH=td, **dp_pair.THREADS), capture_output=True)
        result.check_returncode()
        rows = [json.loads(line) for line in result.stdout.splitlines() if line]
        if (len(rows) != len(docs) or {Path(r["source"]).resolve() for r in rows} != {p.resolve() for p in docs}
                or any(r["already_parsed"] or r["note"] for r in rows)):
            raise ValueError("Incomplete or degraded parse")
        retries = sum(r["attempts"]-1 for r in rows)
        classes = Counter(line.split()[1] for line in result.stderr.decode().splitlines()
                          if line.startswith("retry-probe "))
        if sum(classes.values()) != retries:
            raise ValueError("Unaccounted retry")
        md = benchmark.fingerprint(benchmark.guard.markdown(export, docs))
        accounting, _ = dp_pair.account(export)
        return dict(binary_sha256=benchmark.digest(args.binary), inputs=len(rows), jobs=records["jobs"],
                    logical_cpus=sorted(os.sched_getaffinity(0)), markdown_sha256=md,
                    reference_match=md == expected["markdown_sha256"], accounting=accounting,
                    retries=retries, causes=classes)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    patch = actions.add_parser("instrument")
    patch.add_argument("root", type=Path)
    run = actions.add_parser("run")
    for field in ("reference", "binary", "library", "pdfs", "pdfium"):
        run.add_argument("--" + field, type=Path, required=True)
    args = parser.parse_args()
    if args.action == "instrument":
        instrument(args.root)
    else:
        print(json.dumps(probe(args), indent=2))
