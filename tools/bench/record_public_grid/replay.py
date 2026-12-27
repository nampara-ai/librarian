"""Reproduce the four official PDF page probe. Only aggregate measurements leave the temporary directory.

Tested with Python 3.12, PyMuPDF 1.26.6, pdftotext 25.03.0 and blake3 1.0.12.
Use --sources DIR to read local pinned copies named act.pdf, ohio.pdf, treasury.pdf,
us.pdf. Otherwise the script fetches the four pinned official sources using curl.
Use a private TMPDIR outside the checkout. One CPU can be selected with taskset.
"""

import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

from prepare import SOURCES, sha

HERE = Path(__file__).resolve().parent
# The portable scorer sorts imports to satisfy the repository lint rules.
# Private pre-run scorer SHA-256: dc878c17c62c13ec850278cf408a67a1eaeefaca9aae8c39ae4308c5f7339c3e
SCORER = "89577039455b497ab34f7a88a2a21dbb333883167032a7928f71570902ca166e"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("rootplus", "candidate", "pdfium"):
        parser.add_argument("--" + key, type=Path, required=True)
    parser.add_argument("--sources", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="financial-probe-") as tmp:
        run(Path(tmp).resolve(), args)


def run(work, args):
    import sys

    if sys.flags.optimize:
        raise ValueError("Run Python with assertions enabled")
    if sha((HERE / "score.py").read_bytes()) != SCORER:
        raise ValueError("Scorer differs from the pre-run digest")
    for k, (url, digest) in SOURCES.items():
        target = work / (k + ".pdf")
        if args.sources:
            shutil.copyfile(args.sources / target.name, target)
        else:
            subprocess.run(
                [
                    "curl",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--proto",
                    "=https",
                    "--max-time",
                    "120",
                    "--retry",
                    "1",
                    "-o",
                    target,
                    url,
                ],
                check=True,
            )
        if sha(target.read_bytes()) != digest:
            raise ValueError(f"Published file digest changed for {k}")
    for name in ("prepare.py", "source_audit.py", "score.py", "wrap_audit.py"):
        shutil.copyfile(HERE / name, work / name)
    for script in ("prepare.py", "source_audit.py"):
        subprocess.run([sys.executable, "-B", script], check=True, cwd=work, stdout=sys.stderr)
    (work / "bin").mkdir()
    binaries = []
    for name in ("rootplus", "candidate"):
        binary = work / "bin" / name
        shutil.copy2(getattr(args, name), binary)
        binaries.append(binary)
        cmd = [
            binary,
            "--library",
            work / (name + "-library"),
            "parse",
            work / "input",
            "--plain",
            "--furniture",
            "--words",
            "--jobs",
            "1",
            "--create-output",
            "--pdfium",
            args.pdfium.resolve(),
            "-o",
            work / name,
            "--json",
        ]
        subprocess.run(cmd, cwd=work, check=True, stdout=subprocess.DEVNULL)
    out = subprocess.check_output([sys.executable, "-B", "score.py", *binaries], cwd=work)
    result = json.loads(out)
    result["pdfium_sha256"] = sha(args.pdfium.read_bytes())
    result["posthoc_wrap"] = json.loads(
        subprocess.check_output([sys.executable, "-B", "wrap_audit.py"], cwd=work)
    )
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
