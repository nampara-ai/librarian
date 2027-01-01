"""Paired recognition on all 800 English OCRBench v2 crop inputs."""

import argparse
import json
import os
import shutil
import time
from pathlib import Path

from PIL import Image

if __package__:
    from .optical import Reader
else:
    from optical import Reader


def compare(work, out, model, lanes):
    reader = Reader(model)
    index = json.loads((work / "index.json").read_text())
    rows = [
        r.copy()
        for r in index
        if r["subset"] == "crop_recognition_en" and r["benchmark_id"] == "ocrbench_v2"
    ]
    if len(rows) != 800:
        raise ValueError("Missing English crop inputs")
    out.mkdir(parents=True)
    with (out / "optical.jsonl").open("x") as f:
        for i, row in enumerate(rows):
            path = work / str(row["lane"]) / "images" / row["name"]
            row["lane"] = i % lanes
            target = out / str(row["lane"]) / "images" / row["name"]
            target.parent.mkdir(exist_ok=True, parents=True)
            try:
                os.link(path, target)
            except OSError:
                shutil.copyfile(path, target)
            with Image.open(path) as orig:
                im = orig.copy()
            im.thumbnail((4096, 512))
            start = time.perf_counter()
            try:
                obs = reader.read(im)
                text = obs["text"]
                status = "read" if text else "empty"
            except (ValueError, RuntimeError):
                text, status = "", "failed"
            elapsed = (time.perf_counter() - start) * 1000
            result = dict(row, prediction=text, words=[], status=status, elapsed_ms=elapsed)
            f.write(json.dumps(result) + "\n")
    (out / "index.json").write_text(json.dumps(rows))


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("work", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("model", type=Path)
    p.add_argument("--lanes", type=int, default=1)
    a = p.parse_args()
    compare(a.work, a.out, a.model, a.lanes)
