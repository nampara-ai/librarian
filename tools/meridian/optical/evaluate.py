"""Measure held-out rendered controls against a locally fitted model."""

import argparse
import json
import platform
import string
import time
from pathlib import Path
from statistics import median

import numpy as np
import PIL
from backend import Reader
from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps
from train import DEFAULT_FONTS, digest

# No dictionary or schema is supplied to the reader.
CASES = {
    "61": ["61"],
    "6l": ["6l"],
    "6I": ["6I"],
    "signed": ["-$1,258.90", "+63.49", "-0.05", "+$723.16"],
    "digits": ["1234567890", "084", "1919", "73.28"],
    "Latin": [
        "Librarian Studio",
        "Index 120",
        "Amount Due",
        "Chapter 4",
        "A rapid change",
        "Review",
        "Printing",
        "Label X",
        "Coast",
        string.ascii_lowercase,
        string.ascii_uppercase,
    ],
}
SIZES = [18, 27, 36]


def controls() -> list[Path]:
    paths = []
    for family in ("lato", "inter", "dm-mono", "merriweather", "work-sans", "raleway"):
        origin = DEFAULT_FONTS / "artifacts" / family
        choices = sorted(origin.glob("*_400Regular.ttf"))
        if len(choices) != 1:
            raise ValueError(f"Specify a set of held-out fonts. Missing test font for {family}")
        paths.append(choices[0])
    return paths


def distance(a: str, b: str) -> int:
    row = list(range(len(a) + 1))
    for j, y in enumerate(b, 1):
        previous, row = row, [j]
        for i, x in enumerate(a, 1):
            row.append(min(row[-1] + 1, previous[i] + 1, previous[i - 1] + (x != y)))
    return row[-1]


def render(face: ImageFont.FreeTypeFont, label: str, degraded: bool) -> Image.Image:
    left, top, right, bottom = face.getbbox(label)
    image = Image.new("L", (right - left + 16, bottom - top + 16), 255)
    ImageDraw.Draw(image).text((8 - left, 8 - top), label, fill=0, font=face)
    if degraded:
        image = image.filter(ImageFilter.GaussianBlur(0.7))
        image = ImageOps.invert(image).point(lambda value: 35 + value * 0.55)
    return image


def summarize(rows: list[dict]) -> dict:
    count = sum(r["length"] for r in rows)
    errors = sum(r["distance"] for r in rows)
    return {
        "crops": len(rows),
        "exact": sum(r["distance"] == 0 for r in rows),
        "all_in_top5": sum(r["covered"] for r in rows),
        "characters": count,
        "edits": errors,
        "cer": round(errors / count, 5),
        "median_ms": round(median(r["ms"] for r in rows), 3),
        "us_per_character": round(1000 * sum(r["ms"] for r in rows) / count, 2),
    }


def measure(directory: Path, paths: list[Path]) -> dict:
    identity = json.loads((directory / "identity.json").read_text())
    train_hashes = {r["sha256"] for r in identity["fonts"]}
    fonts = [{"name": path.name, "sha256": digest(path)} for path in paths]
    test_hashes = {r["sha256"] for r in fonts}
    if len(test_hashes) != len(paths) or train_hashes.intersection(test_hashes):
        raise ValueError("Expected unique test fonts disjoint from training")
    reader = Reader(directory)
    for tone in (0, 70, 255):
        result = reader.read(Image.new("L", (163, 51), tone))
        if result["glyphs"] or result["text"]:
            raise ValueError("Spurious reading on a uniform image")

    hidden = Image.new("RGBA", (80, 40), "white")
    ImageDraw.Draw(hidden).rectangle((20, 8, 35, 30), fill=(0, 0, 0, 0))
    if reader.read(hidden)["text"]:
        raise ValueError("Transparent ink appeared in the transcription")
    rows = []
    for path in paths:
        for size in SIZES:
            face = ImageFont.truetype(str(path), size)
            for group, labels in CASES.items():
                for label in labels:
                    for condition in ("clean", "blurred_inverse"):
                        image = render(face, label, condition == "blurred_inverse")
                        start = time.perf_counter_ns()
                        result = reader.read(image)
                        elapsed = time.perf_counter_ns() - start
                        x = 0
                        choices = []
                        for glyph in result["glyphs"]:
                            left, t, r, b = glyph["box"]
                            if not (x <= left < r <= image.width and 0 <= t < b <= image.height):
                                raise ValueError("Invalid half-open crop coordinates")
                            x = r
                            options = glyph["alternatives"]
                            scores = [candidate["score"] for candidate in options]
                            if len(scores) != 5 or sorted(scores, reverse=True) != scores:
                                raise ValueError("Invalid candidate ordering")
                            choices.append({candidate["text"] for candidate in options})
                        letters = label.replace(" ", "")
                        covered = len(letters) == len(choices) and all(
                            c in alternatives
                            for c, alternatives in zip(letters, choices, strict=True)
                        )
                        rows.append(
                            {
                                "group": group,
                                "condition": condition,
                                "font": path.name,
                                "length": len(label),
                                "distance": distance(label, result["text"]),
                                "covered": covered,
                                "ms": elapsed / 1_000_000,
                            }
                        )
    return {
        "host": [
            platform.system(),
            platform.machine(),
            platform.python_version(),
            np.__version__,
            PIL.__version__,
        ],
        "training": identity,
        "test_fonts": fonts,
        "uniform_controls_passed": 3,
        "transparent_control_passed": True,
        "parameters_sha256": digest(directory / "parameters.npz"),
        "all": summarize(rows),
        "groups": {key: summarize([r for r in rows if r["group"] == key]) for key in CASES},
        "by_font": {p.name: summarize([r for r in rows if r["font"] == p.name]) for p in paths},
        "conditions": {
            key: summarize([r for r in rows if r["condition"] == key])
            for key in ("clean", "blurred_inverse")
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("fonts", nargs="*", type=Path)
    args = parser.parse_args()
    print(json.dumps(measure(args.directory, args.fonts or controls()), indent=2))
