"""One-worker Linux receipt for each independent document cohort."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time

MODES = {
    "fast": [],
    "select": ["--ocr=selective"],
    "layout": ["--ocr=selective", "--structure=all"],
    "standard": ["--ocr=standard", "--structure=all"],
}


def run(rev, mode, group):
    binary = Path("bin") / rev
    source = Path("paired/corpus" if group == "paired" else group) / "pdfs"
    if not list(source.glob("*.pdf")):
        raise FileNotFoundError(source)
    dest = Path("out") / f"{rev}-{mode}" / group
    dest.mkdir(exist_ok=False, parents=True)
    argv = [
        str(binary), "--library", str(Path("lib").resolve()), "parse", str(source),
        "-o", str(dest), "--create-output", "--words", "--json", "--furniture",
        "--page-markers", "--jobs", "1", "--pdfium", os.environ["PDFIUM"], *MODES[mode],
    ]
    env = dict(os.environ, OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1", PATH="/nonexistent")
    start = time.monotonic()
    with (dest / "stdout").open("w") as out, (dest / "stderr").open("w") as err:
        proc = subprocess.Popen(argv, stdout=out, stderr=err, env=env)
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
    report = dict(
        rev=rev, mode=mode, group=group, wall=round(time.monotonic() - start, 3),
        maxrss_KiB=usage.ru_maxrss, code=proc.returncode,
        count=len(list(dest.glob("*.layout.json"))),
        sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
    )
    (dest / "receipt.json").write_text(json.dumps(report))
    print(report, flush=True)


if __name__ == "__main__":
    rev, mode, *groups = sys.argv[1:]
    for group in groups:
        run(rev, mode, group)
