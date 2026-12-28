"""Run the independent audit on one directory and retain coverage alongside the flags."""
from pathlib import Path
from collections import Counter
import fitz
import argparse
import subprocess
import json
import os


def audit(program, source, output, mode):
    files = sorted(source.glob("*.pdf"))
    if not files:
        raise ValueError("No PDF inputs")
    output.mkdir(parents=True)
    for pdf in files:
        command = [program, "--library", os.environ["LIB"], "audit-digits", pdf,
                   "--pdfium", os.environ["PDFIUM"]]
        if mode:
            command.append(mode)
        report = json.loads(subprocess.check_output(command))
        with fitz.open(pdf) as doc:
            expected = list(range(1, len(doc) + 1))
        if [p["page"] for p in report["pages"]] != expected:
            raise ValueError(f"Incomplete page coverage for {pdf}")
        ids = Counter(f["page"] for f in report["findings"])
        if (set(ids).difference(expected)
                or any(ids[p["page"]] != p["flagged"] for p in report["pages"])):
            raise ValueError(f"Incomplete audit report for {pdf}")
        for key, ext in [("pages", "coverage"), ("findings", "audit")]:
            dest = output / f"{pdf.stem}.{ext}.json"
            dest.write_text(json.dumps(report[key])+"\n")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for arg in ["program", "source", "output"]:
        cli.add_argument(arg, type=Path)
    modes = cli.add_mutually_exclusive_group()
    for mode in ('--private-use', '--shifted'):
        modes.add_argument(mode, action='store_const', dest='mode', const=mode)
    args = cli.parse_args()
    audit(args.program.resolve(), args.source, args.output, args.mode)
