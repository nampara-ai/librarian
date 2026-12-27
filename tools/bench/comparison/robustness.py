"""Reproduce the frozen regression collections for tools/bench/sweep.py.

Extract regular PDFs only into a fresh directory. Aggregate results are
comparable by file count for each revision. Dedupe within each collection.
"""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tarfile
import tempfile

PINS = {
    "jsvine/pdfplumber": ("af4c1b149d736e876197c345a6b0378d17b3d189", 82),
    "camelot-dev/camelot": ("94885b1b5f0439454451145ae7aa33d7cbaf58a8", 140),
    "mozilla/pdf.js": ("901028623eabe97a7bd611627200d4a3659de4aa", 1134),
    "py-pdf/pypdf": ("4b6ca7cbc4ff90ddd5280053afe364cba9db25d9", 75),
    "pdfminer/pdfminer.six": ("0bd92531dde2a51931503ddfacf26d8c529c0b63", 56),
    "ocrmypdf/OCRmyPDF": ("ef39ccadc68c6a1a09c017ffa74023f68d8ad016", 43),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out", type=Path)
    args = parser.parse_args()
    args.out.mkdir(parents=True)
    for name, (commit, count) in PINS.items():
        root = args.out / name.split("/")[-1]
        root.mkdir()
        with tempfile.TemporaryDirectory() as tmp:
            arc = Path(tmp) / "archive.tgz"
            subprocess.run(["curl", "-fsSL", "--retry", "2", "--max-time", "180",
                            f"https://codeload.github.com/{name}/tar.gz/{commit}", "-o", str(arc)],
                           check=True)
            with tarfile.open(arc) as tf:
                for member in tf:
                    if member.isfile() and member.name.lower().endswith(".pdf"):
                        b = tf.extractfile(member).read()
                        (root / (hashlib.sha256(b).hexdigest() + ".pdf")).write_bytes(b)
        if len(list(root.glob("*.pdf"))) != count:
            raise ValueError("collection size changed for " + name)
        print(name, count)


if __name__ == "__main__":
    main()
