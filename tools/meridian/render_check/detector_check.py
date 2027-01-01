"""Detector input and localized phrase check on the two oversize posters.

python detector_check.py LIBRARIAN_ROOT MANIFEST PDF_DIR ENGINE_DIR > detector-results.json

ENGINE_DIR has det/ and rec/ weights pinned in Librarian's engine-assets.json.
Requires Meridian Spotter dependencies. See dpi_compare.py for PDF controls.
"""

import json
import math
import sys
from pathlib import Path

from dpi_compare import CAP, CASES, MANIFEST_HASH, fit_scale, render, sha


class TensorLog:
    def __init__(self, actual):
        self.actual = actual
        self.shapes = []

    def get_inputs(self):
        return self.actual.get_inputs()

    def run(self, outputs, inputs):
        self.shapes.append(next(iter(inputs.values())).shape)
        return self.actual.run(outputs, inputs)


def check(root, manifest, directory, engines):
    sys.path.insert(0, str(root / "tools" / "meridian"))
    import cv2
    import onnxruntime as ort
    from capture import Source, visible_tokens
    from spot import Spotter
    from visible_score import check_page

    if sha(manifest) != MANIFEST_HASH:
        raise ValueError("Check the public controls manifest")
    docs = {d["id"]: d for d in json.loads(manifest.read_bytes())["documents"]}
    reader = Spotter(engines / "det", engines / "rec")
    reader.detector = TensorLog(reader.detector)
    output = []
    for key, page_no in CASES[:2]:
        path = directory / (key + ".pdf")
        if sha(path) != docs[key]["sha256"]:
            raise ValueError("Unexpected PDF")
        ref = next(p for p in docs[key]["pages"] if p["physical_page"] == page_no)
        src = Source(path)
        page = src.doc[page_no - 1]
        w, h = page.get_size()
        if w * h * 6.25 > 34_000_000:
            raise ValueError("Outside the intended range for the fixed-resolution control")
        for name, scale in [
            ("fixed180", 180 / 72),
            ("post5", min(2.5, 2.5 * math.sqrt(CAP / (w * h * 2.5**2)))),
            ("strict5", fit_scale(w, h)),
            ("meridian", None),
        ]:
            image = src.page(page_no, 216, False)[0] if scale is None else render(page, scale)
            reader.detector.shapes.clear()
            candidates, info = reader.page(image)
            for word in candidates:
                word["box"] = list(map(round, word["box"]))
            candidates = [
                t for t in candidates if t["box"][2] > t["box"][0] and t["box"][3] > t["box"][1]
            ]
            words = visible_tokens(image, candidates, info)
            observed = {
                "status": "read" if words else "uncertain",
                "words": words,
                "width": image.width,
                "height": image.height,
            }
            counts, _ = check_page(ref, observed, "missing")
            row = {
                "id": key,
                "page": page_no,
                "method": name,
                "image_size": image.size,
                "tensors": list(reader.detector.shapes),
                "regions": info["regions"],
                "words": len(words),
                "hits": counts["phrases_matched"],
                "phrases": counts["phrases"],
            }
            output.append(row)
            print(row, file=sys.stderr, flush=True)
            image.close()
            del image
        page.close()
        src.close()
    print(
        json.dumps(
            {
                "edge": reader.edge,
                "reader": reader.reader.name,
                "cv2": cv2.__version__,
                "onnxruntime": ort.__version__,
                "results": output,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    check(*(Path(p).resolve() for p in sys.argv[1:]))
