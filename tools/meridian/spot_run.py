"""Read a prepared partition with local text spotting. Keep failed inputs in order."""

import argparse
import json
import time
from pathlib import Path

from PIL import Image

if __package__:
    from .capture import flatten
    from .spot import Spotter
else:
    from capture import flatten
    from spot import Spotter


def transcript(words):
    lines = []
    last = object()
    for w in words:
        if w["line"] != last:
            lines.append([])
            last = w["line"]
        lines[-1].append(w["text"])
    return "\n".join(" ".join(line) for line in lines)


def process(reader, path, isolated):
    with Image.open(path) as raw:
        image = flatten(raw)
    if all(lo == hi for lo, hi in image.getextrema()):
        return dict(
            status="blank" if image.getpixel((0, 0)) == (255, 255, 255) else "uncertain",
            words=[],
            prediction="",
        )
    words, meta = reader.page(image)
    text = transcript(words)
    if isolated and not text.strip():
        obs = reader.reader.read(image)
        text = obs["text"]
        meta.update(direct_retry=True)
    return dict(words=words, prediction=text, status="read" if text.strip() else "empty", meta=meta)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("engines", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument(
        "--family", choices=["ocrbench_v2", "icdar_series", "cc_ocr"], default="ocrbench_v2"
    )
    parser.add_argument("--edge", type=int, default=960)
    parser.add_argument("--quick", action="store_true")
    parser.add_argument("--shards", type=int, default=1)
    parser.add_argument("--shard", type=int, default=0)
    args = parser.parse_args()
    if not 0 <= args.shard < args.shards or not 320 <= args.edge <= 1920:
        parser.error("Check shard or edge")
    index = json.loads((args.source / "index.json").read_text())
    rows = [
        r
        for r in index
        if r["benchmark_id"] == args.family and r["subset"] != "crop_recognition_en"
    ][args.shard :: args.shards]
    reader = Spotter(
        args.engines / "det", args.engines / ("rec-quick" if args.quick else "rec"), args.edge
    )
    started = time.monotonic()
    failed = 0
    with args.out.open("x") as f:
        for i, row in enumerate(rows, 1):
            path = args.source / str(row["lane"]) / "images" / row["name"]
            try:
                result = process(reader, path, row["cropped"])
            except Exception as e:  # noqa: BLE001
                result = dict(status="failed", words=[], prediction="", error=type(e).__name__)
                failed += 1
            f.write(json.dumps({**row, **result}, ensure_ascii=False, allow_nan=False) + "\n")
            if i == 1 or not i % 10 or i == len(rows):
                f.flush()
                print(i, len(rows), failed, round(time.monotonic() - started, 2), flush=True)


if __name__ == "__main__":
    main()
