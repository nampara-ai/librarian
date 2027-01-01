"""Paired optical measurements on a fixed Latin Modern document and synthetic stressors."""

import argparse
import json
import math
import re
import shutil
import subprocess
import time
import xml.etree.ElementTree as ET
from pathlib import Path
from statistics import median

import pypdfium2 as pdf
from backend import Reader
from evaluate import CASES, SIZES, distance, render
from PIL import Image, ImageDraw, ImageFont, ImageOps
from train import digest

DOCUMENT = Path("/usr/share/doc/fonts-lmodern/lm-info.pdf")
DOCUMENT_SHA = "5907f59e368762a3a2858a6826aab019d0accb367f1b8cc6062d472635579fe6"


def samples(file: Path):
    """Select up to 12 evenly spaced words per physical page, before prediction."""
    if digest(file) != DOCUMENT_SHA:
        raise ValueError("Expected the identified public Latin Modern PDF")
    poppler = shutil.which("pdftotext")
    if not poppler:
        raise RuntimeError("Install Poppler for the PDF comparison")
    text = subprocess.check_output([poppler, "-bbox", str(file.resolve()), "-"])  # noqa: S603
    # Font specimen control glyphs can be illegal XML characters. Keep those
    # words ineligible for the ASCII subset instead of joining their neighbors.
    text = re.sub(rb"[\x00-\x08\x0b\x0c\x0e-\x1f]", b"?", text)
    # Parse local Poppler output for the pinned PDF only.
    pages = ET.fromstring(text).findall(".//{*}page")  # noqa: S314
    doc = pdf.PdfDocument(file)
    try:
        if len(doc) != len(pages):
            raise ValueError("Inconsistent page counts")
        for index, page in enumerate(pages):
            words = [
                word
                for word in page.iterfind(".//{*}word")
                if word.text
                and 3 <= len(word.text) <= 18
                and word.text.isascii()
                and word.text.isalnum()
            ]
            n = min(12, len(words))
            if not n:
                continue
            src = doc[index]
            try:
                bitmap = src.render(scale=2, grayscale=True)
                try:
                    image = bitmap.to_pil().copy()
                finally:
                    bitmap.close()
            finally:
                src.close()
            for i in range(n):
                word = words[math.floor((i + 0.5) * len(words) / n)]
                box = tuple(
                    fn(2 * float(word.attrib[key]))
                    for fn, key in (
                        (math.floor, "xMin"),
                        (math.floor, "yMin"),
                        (math.ceil, "xMax"),
                        (math.ceil, "yMax"),
                    )
                )
                yield word.text, ImageOps.expand(image.crop(box), border=5, fill=255)
    finally:
        doc.close()


def measure(reader: Reader, crops: list[tuple]) -> dict:
    edits = exact = chars = recovered = failed = empty = 0
    times = []
    for label, image in crops:
        start = time.thread_time_ns()
        try:
            result = reader.read(image)
            guess = result["text"]
            recovered += bool(result.get("recovery"))
            empty += not guess
        except (RuntimeError, ValueError):
            failed += 1
            guess = ""
        times.append((time.thread_time_ns() - start) / 1e6)
        chars += len(label)
        exact += label == guess
        edits += distance(label, guess)
    return dict(
        crops=len(crops),
        exact=exact,
        edits=edits,
        characters=chars,
        cer=edits / chars,
        failed=failed,
        empty=empty,
        recovered=recovered,
        median_thread_ms=median(times),
    )


def bridge_controls(reader: Reader) -> dict:
    """Stress the path that prunes all speculative splits in a thin horizontal run."""
    statuses = {"recovered": 0, "read": 0, "failed": 0}
    for width in (100, 240, 4096):
        im = Image.new("L", (width, 24), 255)
        pen = ImageDraw.Draw(im)
        pen.rectangle((1, 3, 8, 21), fill=0)
        pen.line((12, 10, width - 13, 10), fill=0)
        pen.rectangle((width - 8, 3, width - 2, 21), fill=0)
        try:
            result = reader.read(im)
        except RuntimeError:
            statuses["failed"] += 1
            continue
        expected = [[1, 3, 9, 22], [12, 10, width - 12, 11], [width - 8, 3, width - 1, 22]]
        if [g["box"] for g in result["glyphs"]] != expected:
            raise ValueError("Recovery broke the rule or its neighboring geometry")
        statuses["recovered" if result.get("recovery") else "read"] += 1
    return statuses


def rendered_controls(paths: list[Path]):
    for path in paths:
        for size in SIZES:
            face = ImageFont.truetype(str(path), size)
            for labels in CASES.values():
                for label in labels:
                    for inverse in (False, True):
                        yield label, render(face, label, inverse)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path, nargs="+")
    parser.add_argument("--document", type=Path, default=DOCUMENT)
    parser.add_argument("--fonts", type=Path, nargs="+", help="Extra disjoint font controls")
    args = parser.parse_args()
    paths = args.fonts or []
    extra = list(rendered_controls(paths))
    hashes = {digest(p) for p in paths}
    crops = list(samples(args.document))
    rows = []
    for path in args.models:
        if extra:
            truth = json.loads((path / "identity.json").read_text())
            seen = {entry["sha256"] for entry in truth["fonts"]}
            if len(hashes) != len(paths) or hashes.intersection(seen):
                raise ValueError("Use unique fonts disjoint from training")
        reader = Reader(path)
        rows.append(
            dict(
                model=digest(path / "parameters.npz"),
                pdf=measure(reader, crops),
                bridge_controls=bridge_controls(reader),
                extra=measure(reader, extra) if extra else None,
                extra_font_sha256=sorted(hashes),
            )
        )
    print(json.dumps(rows, indent=2))
