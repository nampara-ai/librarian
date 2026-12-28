#!/usr/bin/env python3
"""Run the local threshold experiment with one TIFF page per crop view.

POSIX bench helper. The temporary adapter is visible to this example
process alone. Every input is one bounded strip produced by ruled_review.
"""

import argparse
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

STEP = 48
WIDTH = 384


def remap(tsv, count):
    """Keep word coordinates local to their slot, including after a blank page."""
    header, *rows = tsv.splitlines()
    if not header.startswith("level\tpage_num\t"):
        raise ValueError("expected Tesseract TSV")
    output = [header]
    page = 0
    for row in rows:
        cols = row.split("\t", 11)
        if len(cols) != 12:
            raise ValueError("invalid TSV row")
        if cols[0] == "1":
            page += 1
        if not 1 <= page <= count or int(cols[1]) != page:
            raise ValueError("missing or reordered page")
        if cols[0] == "5":
            x, y, w, h = map(int, cols[6:10])
            if not (0 <= x < x + w <= WIDTH and 0 <= y < y + h <= STEP):
                raise ValueError("word outside its slot")
            cols[7] = str(y + (page - 1) * STEP)
            output.append("\t".join(cols))
    if page != count:
        raise ValueError("incomplete TIFF")
    return "\n".join(output)


def recognize(engine, args):
    if args == ["--list-langs"]:
        subprocess.run([engine, "--list-langs"], check=True, timeout=10)
        return
    if len(args) != 7 or args[1:3] != ["stdout", "-l"] or args[4:] != ["--psm", "6", "tsv"]:
        raise ValueError("unexpected strip invocation")
    with Image.open(args[0], formats=["PNG"]) as sheet:
        if sheet.width != WIDTH or sheet.height % (2 * STEP) or sheet.height > 128 * STEP:
            raise ValueError("unexpected strip size")
        pages = [sheet.crop((0, y, WIDTH, y + STEP)) for y in range(0, sheet.height, STEP)]
    buf = io.BytesIO()
    pages[0].save(buf, format="TIFF", save_all=True, append_images=pages[1:])
    data = subprocess.check_output(
        [engine, "stdin", "stdout", "-l", args[3], "--psm", "7", "tsv"],
        input=buf.getvalue(),
        timeout=28,
    )
    print(remap(data.decode(), len(pages)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reader", type=Path)
    parser.add_argument("image", type=Path)
    parser.add_argument("layout", type=Path)
    parser.add_argument("language", nargs="?", default="eng")
    args = parser.parse_args()
    engine = shutil.which("tesseract")
    if not engine or os.name != "posix":
        parser.error("requires Tesseract and a POSIX test host")
    with tempfile.TemporaryDirectory() as tmp:
        helper = Path(tmp, "tesseract")
        shutil.copyfile(__file__, helper)
        helper.chmod(0o700)
        env = dict(
            os.environ,
            BRUNEL_ENGINE=str(Path(engine).resolve()),
            PATH=tmp + os.pathsep + os.environ["PATH"],
        )
        data = subprocess.check_output(
            [args.reader.resolve(), args.image, args.layout, args.language, "--local-thresholds"],
            env=env,
        )
    result = json.loads(data)
    if result.get("local_thresholds") is not True:
        raise ValueError("wrong reader")
    result["isolated_tiff"] = True
    print(json.dumps(result))


if __name__ == "__main__":
    if Path(sys.argv[0]).name == "tesseract":
        recognize(os.environ.pop("BRUNEL_ENGINE"), sys.argv[1:])
    else:
        main()
