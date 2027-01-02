"""Compare the frozen optical reader and local Tesseract on paired synthetic crops."""

import argparse
import ctypes as ct
import json
import time
from collections import Counter
from ctypes.util import find_library
from pathlib import Path
from statistics import median

from backend import Reader
from evaluate import CASES, SIZES, controls, distance, render
from PIL import Image, ImageFont
from train import digest


class EnglishLine:
    """Keep one local Tesseract session and reset adaptation between images."""

    def __init__(self):
        location = find_library("tesseract")
        if location is None:
            raise RuntimeError("Install libtesseract 5 and its English traineddata for comparison")
        self.lib = ct.CDLL(location)
        ptr, integer, string = ct.c_void_p, ct.c_int, ct.c_char_p
        signatures = {
            "TessVersion": (string,),
            "TessBaseAPICreate": (ptr,),
            "TessBaseAPIInit3": (integer, ptr, string, string),
            "TessBaseAPIGetDatapath": (string, ptr),
            "TessBaseAPISetPageSegMode": (None, ptr, integer),
            "TessBaseAPISetImage": (None, ptr, string, integer, integer, integer, integer),
            "TessBaseAPIGetUTF8Text": (ptr, ptr),
            "TessDeleteText": (None, ptr),
            "TessBaseAPIClearAdaptiveClassifier": (None, ptr),
            "TessBaseAPIDelete": (None, ptr),
        }
        for name, (result, *args) in signatures.items():
            fn = getattr(self.lib, name)
            fn.argtypes = args
            fn.restype = result
        self.api = self.lib.TessBaseAPICreate()
        if not self.api:
            raise MemoryError("Tesseract initialization failed")
        if self.lib.TessBaseAPIInit3(self.api, None, b"eng") != 0:
            self.close()
            raise RuntimeError("Could not load English traineddata")
        self.lib.TessBaseAPISetPageSegMode(self.api, 7)

    def read(self, image: Image.Image) -> str:
        pixels = image.tobytes()
        self.lib.TessBaseAPIClearAdaptiveClassifier(self.api)
        self.lib.TessBaseAPISetImage(self.api, pixels, *image.size, 1, image.width)
        output = self.lib.TessBaseAPIGetUTF8Text(self.api)
        if not output:
            return ""
        try:
            return ct.string_at(output).decode("utf8").rstrip("\r\n\f")
        finally:
            self.lib.TessDeleteText(output)

    def close(self) -> None:
        self.lib.TessBaseAPIDelete(self.api)


def compare(directory: Path, paths: list[Path], reference: EnglishLine) -> dict:
    identity = json.loads((directory / "identity.json").read_text())
    seen = {row["sha256"] for row in identity["fonts"]}
    hashes = {digest(path) for path in paths}
    if len(hashes) != len(paths) or hashes.intersection(seen):
        raise ValueError("Expected unique test fonts disjoint from training")
    model = Reader(directory)
    runs = {"optical": Counter(), "tesseract": Counter()}
    times = {name: [] for name in runs}
    paired = Counter()
    categories = {group: Counter() for group in CASES}
    for path in paths:
        for size in SIZES:
            face = ImageFont.truetype(str(path), size)
            for group, labels in CASES.items():
                for label in labels:
                    for inverse in (False, True):
                        crop = render(face, label, inverse)
                        start = time.perf_counter_ns()
                        first = model.read(crop)["text"]
                        middle = time.perf_counter_ns()
                        second = reference.read(crop)
                        end = time.perf_counter_ns()
                        times["optical"].append((middle - start) / 1e6)
                        times["tesseract"].append((end - middle) / 1e6)
                        for name, text in (("optical", first), ("tesseract", second)):
                            counts = runs[name]
                            counts["crops"] += 1
                            counts["exact"] += text == label
                            counts["empty"] += not text
                            counts["characters"] += len(label)
                            counts["edits"] += distance(label, text)
                            categories[group][name] += text == label
                            if group in {"6l", "6I"}:
                                categories[group][name + "_false_61"] += text == "61"
                        categories[group]["n"] += 1
                        paired["both_exact"] += first == second == label
                        paired["agree_wrong"] += first == second != label
                        paired["optical_only_exact"] += first == label != second
                        paired["tesseract_only_exact"] += second == label != first
                        paired["different_both_wrong"] += first != second and label not in (
                            first,
                            second,
                        )
    data = Path(reference.lib.TessBaseAPIGetDatapath(reference.api).decode()) / "eng.traineddata"
    return {
        "tesseract_version": reference.lib.TessVersion().decode(),
        "eng_sha256": digest(data),
        "parameters_sha256": digest(directory / "parameters.npz"),
        "paired": paired,
        "exact_by_group": categories,
        "summary": {
            name: {
                **counts,
                "cer": counts["edits"] / counts["characters"],
                "median_ms": median(times[name]),
            }
            for name, counts in runs.items()
        },
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("fonts", nargs="*", type=Path)
    args = parser.parse_args()
    engine = EnglishLine()
    try:
        print(json.dumps(compare(args.directory, args.fonts or controls(), engine), indent=2))
    finally:
        engine.close()
