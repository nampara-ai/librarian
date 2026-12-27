"""One-shot CPU experiment on two fixed subsets of the locked replication PDFs.

Reuse the training prompt, whole-page render and token limit. The Rust replay
reports declined proposals, including truncated outputs, as a return to Fast.
This experiment has known crops and a tiny sample. It cannot score production
localization or the long-lived server.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time

import fitz

from table_student import labels, matrix


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reader", "model", "teacher", "pdfium", "data", "scratch"):
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--replay", action="store_true", help="use existing replies from the scratch directory")
    parser.add_argument("--followup", action="store_true", help="read cases 006-009 with two CPU threads")
    args = parser.parse_args()
    threads = "2" if args.followup else "1"
    if not args.replay:
        args.scratch.mkdir(mode=0o700)
    manifest = Path(__file__).resolve().parents[2] / "review/teacher-trial/replication.sha256"
    for row in manifest.read_text().splitlines():
        digest, name = row.split()
        if hashlib.sha256((args.data / name).read_bytes()).hexdigest() != digest:
            raise ValueError("replication hash mismatch")
    totals = dict(pages=0, native_exact=0, accepted=0, incorrect_adoptions=0,
                  helped=0, hurt=0, final_exact=0)
    hashes = {}
    start = time.monotonic()
    for i in (range(6, 10) if args.followup else range(6)):
        key = f"{i:03d}"
        pdf = args.data / (key + ".pdf")
        image = args.scratch / (key + ".png")
        reply = args.scratch / (key + ".txt")
        if not args.replay:
            with fitz.open(pdf) as doc:
                doc[0].get_pixmap(matrix=fitz.Matrix(2, 2)).save(image)
            with reply.open("wb") as out, (args.scratch / (key + ".log")).open("wb") as log:
                subprocess.run([args.reader, "--model", args.model / "model.gguf",
                                "--mmproj", args.model / "projector.gguf", "--offline",
                                "-ngl", "0", "--no-mmproj-offload", "--threads", threads,
                                "--threads-batch", threads, "--ctx-size", "12288", "--temp",
                                "0", "--seed", "0", "--no-warmup", "--image", image,
                                "-p", "grounding", "-n", "900"], check=True,
                               stdin=subprocess.DEVNULL, stdout=out, stderr=log)
        hashes[key] = hashlib.sha256(reply.read_bytes()).hexdigest()
        result = json.loads(subprocess.check_output(
            [args.teacher, args.pdfium, args.scratch, pdf]))
        expected = labels(pdf.with_suffix(".json"))
        before = matrix(result["fast"]) == expected
        used = result["teacher"] is not None
        after = matrix(result["teacher"]) == expected if used else before
        totals["pages"] += 1
        totals["native_exact"] += before
        totals["accepted"] += used
        totals["incorrect_adoptions"] += used and not after
        totals["helped"] += after and not before
        totals["hurt"] += before and not after
        totals["final_exact"] += after
    print(json.dumps(dict(results=totals, replay=args.replay, seconds=time.monotonic()-start,
                          reply_sha256=hashes), indent=2))


if __name__ == "__main__":
    main()
