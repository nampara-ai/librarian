"""Private thumbnail overlap screen for the SoMark sample. Writes counts only.

Requires numpy and pymupdf. Compares rendered appearance, not source lineage.
"""
import argparse
import json
from pathlib import Path

import numpy as np
import pymupdf as fitz


def render(files):
    vectors = []
    for f in files:
        with fitz.open(f) as doc:
            for page in doc:
                box = page.rect
                pix = page.get_pixmap(matrix=fitz.Matrix(64 / box.width, 64 / box.height),
                                      colorspace=fitz.csGRAY, alpha=False, annots=False)
                if pix.width < 64 or pix.height < 64:
                    raise ValueError("Thumbnail undersized")
                x = np.frombuffer(pix.samples, dtype=np.uint8).reshape(pix.height, pix.width)
                x = x[:64, :64].astype(np.float64).flatten()
                x -= x.mean()
                norm = np.linalg.norm(x)
                vectors.append(x / norm if norm else x)
    return np.asarray(vectors)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--sample", type=Path, default=Path("sample"))
    ap.add_argument("--dp", type=Path, required=True)
    ap.add_argument("--pb", type=Path, required=True)
    args = ap.parse_args()
    fitz.TOOLS.mupdf_display_errors(False)
    fitz.TOOLS.mupdf_display_warnings(False)
    pb = set()
    for group in ("table", "text_content", "text_formatting"):
        for line in (args.pb / (group + ".jsonl")).read_text().splitlines():
            if line.strip():
                path = (args.pb / json.loads(line)["pdf"]).resolve()
                if not path.is_relative_to(args.pb.resolve()):
                    raise ValueError("Invalid input path")
                pb.add(path)
    dp = sorted(args.dp.glob("*.pdf"))
    sample = sorted((args.sample / "pdfs").glob("*.pdf"))
    if (len(sample), len(dp), len(pb)) != (80, 200, 1010):
        raise ValueError("Input sizes differ from locked sets")
    if not all(p.is_file() for p in pb):
        raise ValueError("ParseBench data download is incomplete")
    X = render(sample)
    if len(X) != 80 or not np.linalg.norm(X, axis=1).all():
        raise ValueError("Invalid raster sample")
    cutoff = 0.92
    result = dict(pages=len(X), cutoff=cutoff, internal_pairs=int(np.sum(np.triu(X @ X.T, 1) >= cutoff)))
    for name, files in [("dp", dp), ("pb", sorted(pb))]:
        Y = render(files)
        sim = X @ Y.T
        result[name] = dict(documents=len(files), pages=len(Y),
                            blank_thumbnails=int((np.linalg.norm(Y, axis=1) == 0).sum()),
                            flagged_pairs=int(np.sum(sim >= cutoff)),
                            peak_correlation=float(sim.max()))
    print(json.dumps(result, indent=2))
    if result["dp"]["flagged_pairs"] or result["pb"]["flagged_pairs"]:
        raise SystemExit("Potential overlap. Withhold external claims until reviewed.")


if __name__ == "__main__":
    main()
