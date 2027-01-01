"""Run direct CTC recognition on a collection of isolated, pre-cropped images."""

import argparse
import hashlib
import json
import time
from pathlib import Path

from PIL import Image

if __package__:
    from .capture import flatten
    from .lines import LineReader, view
else:
    from capture import flatten
    from lines import LineReader, view


def inputs(source):
    if source.is_dir():
        rows = json.loads((source / "index.json").read_text())
        for row in rows:
            if row["subset"] != "crop_recognition_en":
                raise ValueError("Only isolated crops can be processed here")
            yield source / str(row["lane"]) / "images" / row["name"]
    else:
        with source.open() as f:
            for item in f:
                yield Path(json.loads(item)["image"])


def one_pass(reader, files, transform, stretch, pad, batch_size):
    def batch(positions):
        try:
            result = reader.batch([images[i] for i in positions], stretch, pad)
            for i, observation in zip(positions, result, strict=True):
                predictions[i] = observation
        except Exception as exc:  # noqa: BLE001
            if len(positions) > 1:
                for i in positions:
                    batch([i])
            else:
                predictions[positions[0]] = dict(
                    text="", confidence=0.0, floor=0.0, steps=[], error=type(exc).__name__
                )

    # Width buckets give deterministic padding independent of input order.
    images = []
    predictions = [None] * len(files)
    groups = {}
    for i, path in enumerate(files):
        try:
            with Image.open(path) as im:
                image = view(flatten(im), transform)
            width = min(1536, max(pad, round(48 * stretch * image.width / image.height + 0.5)))
            groups.setdefault((width + 31) // 32, []).append(i)
            images.append(image)
        except (OSError, ValueError) as e:
            images.append(None)
            predictions[i] = dict(
                text="", confidence=0.0, floor=0.0, steps=[], error=type(e).__name__
            )
    for group in groups.values():
        for offset in range(0, len(group), batch_size):
            batch(group[offset : offset + batch_size])
    return predictions


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("model", type=Path)
    p.add_argument(
        "--view",
        default="original",
        choices=["original", "contrast", "edge", "turn_left", "turn_right"],
    )
    p.add_argument("--stretch", type=float, default=1.0)
    p.add_argument("--pad", type=int, choices=[64, 160, 320], default=64)
    p.add_argument("--batch", type=int, default=12)
    p.add_argument("--limit", type=int)
    opt = p.parse_args()
    if opt.batch < 1 or not 0.2 <= opt.stretch <= 3:
        p.error("invalid batch or stretch")
    files = list(inputs(opt.source))[: opt.limit]
    reader = LineReader(opt.model)
    opt.out.parent.mkdir(exist_ok=True, parents=True)
    started = time.monotonic()
    with opt.out.open("x") as f:
        for offset in range(0, len(files), 128):
            block = files[offset : offset + 128]
            observations = one_pass(reader, block, opt.view, opt.stretch, opt.pad, opt.batch)
            for path, obs in zip(block, observations, strict=True):
                obs["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
                f.write(json.dumps(obs, ensure_ascii=False) + "\n")
            f.flush()
            print(
                reader.name, offset + len(block), round(time.monotonic() - started, 3), flush=True
            )


if __name__ == "__main__":
    main()
