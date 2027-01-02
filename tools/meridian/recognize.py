"""Run direct CTC recognition on a collection of isolated, pre-cropped images."""

import argparse
import hashlib
import io
import json
import os
import tempfile
import time
from contextlib import contextmanager
from itertools import islice
from pathlib import Path

from PIL import Image

if __package__:
    from .assets import recipe
    from .lines import LineReader, scaled_width, view, visible
else:
    from assets import recipe
    from lines import LineReader, scaled_width, view, visible


def inputs(source):
    if source.is_dir():
        rows = json.loads((source / "index.json").read_text())
        for row in rows:
            if row["subset"] != "crop_recognition_en":
                raise ValueError("Only isolated crops can be processed here")
            path = source / str(row["lane"]) / "images" / row["name"]
            if not path.resolve().is_relative_to(source.resolve()):
                raise ValueError("Invalid crop path")
            yield path
    else:
        with source.open() as f:
            for item in f:
                yield Path(json.loads(item)["image"])


@contextmanager
def new_output(path):
    """Publish complete results exactly once. A failed run leaves no partial cache."""
    path.parent.mkdir(exist_ok=True, parents=True)
    if path.exists():
        raise FileExistsError(path)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf8", dir=path.parent) as f:
        yield f
        f.flush()
        os.link(f.name, path)


def load_crop(path):
    """Digest the exact input snapshot used by PIL."""
    sha = None
    try:
        payload = path.read_bytes()
        sha = hashlib.sha256(payload).hexdigest()
        with Image.open(io.BytesIO(payload)) as raw:
            image = visible(raw)
            if image is raw:
                image = raw.copy()
        return image, sha, None
    except (OSError, ValueError, SyntaxError, Image.DecompressionBombError) as exc:
        return None, sha, type(exc).__name__


def blocks(paths, max_pixels=12_000_000):
    current = []
    pixels = 0
    for path in paths:
        record = load_crop(path)
        image = record[0]
        count = image.width * image.height if image else 0
        if current and (len(current) == 128 or pixels + count > max_pixels):
            yield current
            current, pixels = [], 0
        current.append(record)
        pixels += count
    if current:
        yield current


def failed(error):
    return dict(text="", confidence=0.0, floor=0.0, steps=[], error=error)


def direct_block(reader, block, transform, stretch, pad, batch_size):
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
                predictions[positions[0]] = failed(type(exc).__name__)

    images = {}
    predictions = [None] * len(block)
    groups = {}
    for i, (source, _sha, error) in enumerate(block):
        if error:
            predictions[i] = failed(error)
            continue
        try:
            image = view(source, transform)
            width = max(pad, scaled_width(image, stretch))
            groups.setdefault((width + 31) // 32, []).append(i)
            images[i] = image
        except (OSError, ValueError) as exc:
            predictions[i] = failed(type(exc).__name__)
    for group in groups.values():
        for offset in range(0, len(group), batch_size):
            batch(group[offset : offset + batch_size])
    return predictions


def one_pass(reader, files, transform, stretch, pad, batch_size):
    return [
        item
        for block in blocks(files)
        for item in direct_block(reader, block, transform, stretch, pad, batch_size)
    ]


def write_block(stream, block, observations, settings):
    for (_, sha, _), obs in zip(block, observations, strict=True):
        row = dict(obs, sha256=sha, recipe=settings)
        stream.write(json.dumps(row, ensure_ascii=False, allow_nan=False) + "\n")
    stream.flush()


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
    if opt.batch < 1 or not 0.2 <= opt.stretch <= 3 or (opt.limit is not None and opt.limit < 1):
        p.error("invalid batch, stretch or limit")
    files = islice(inputs(opt.source), opt.limit)
    reader = LineReader(opt.model)
    settings = recipe(reader.network, opt.view, opt.stretch, opt.pad)
    started = time.monotonic()
    count = 0
    with new_output(opt.out) as f:
        for block in blocks(files):
            observations = direct_block(reader, block, opt.view, opt.stretch, opt.pad, opt.batch)
            write_block(f, block, observations, settings)
            count += len(block)
            print(reader.name, count, round(time.monotonic() - started, 3), flush=True)


if __name__ == "__main__":
    main()
