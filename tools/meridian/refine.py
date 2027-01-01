"""Adaptive rereads of uncertain crops using the same local visual model."""

import argparse
import json
import time
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter, ImageOps

if __package__:
    from .capture import digest, flatten
    from .recognize import inputs
    from .selection import key, rows_for
    from .sequence import SequenceReader
else:
    from capture import digest, flatten
    from recognize import inputs
    from selection import key, rows_for
    from sequence import SequenceReader


def uncertain(ar, others):
    text = key(ar["text"])
    return (
        not text
        or ar["confidence"] < 0.85
        or not any(text == key(x["text"]) for x in others if not x.get("error"))
    )


def resize(image):
    scale = min(192 / image.height, 768 / image.width)
    return image.resize(
        (max(1, round(image.width * scale)), max(1, round(image.height * scale))),
        Image.Resampling.LANCZOS,
    )


def align(image):
    """Estimate baseline slope by maximizing projected horizontal edge concentration."""
    image = resize(image)
    pixels = np.asarray(image.convert("L"), dtype=np.float32)
    delta = np.abs(np.diff(pixels, axis=0))
    if delta.size == 0 or not delta.max():
        return image
    ys, xs = np.where(delta >= max(8, float(np.percentile(delta, 88))))
    if len(ys) < 24:
        return image
    strength = delta[ys, xs]
    angles = list(range(-32, 33, 2))

    def score(angle):
        t = np.deg2rad(angle)
        pos = np.rint((ys * np.cos(t) - xs * np.sin(t)) * 0.5).astype(int)
        hist = np.bincount(pos - pos.min(), weights=strength)
        return float(hist @ hist) / (1 + abs(angle) * 0.004)

    peak = max(angles, key=score)
    if not peak or score(peak) < score(0) * 1.12:
        return image
    border = np.asarray(image)
    color = tuple(
        int(c)
        for c in np.median(
            np.concatenate([border[0], border[-1], border[:, 0], border[:, -1]]), axis=0
        )
    )
    rotated = image.rotate(peak, Image.Resampling.BICUBIC, expand=True, fillcolor=color)
    h = min(rotated.height, int(image.height / np.cos(np.deg2rad(peak))))
    top = (rotated.height - h) // 2
    return rotated.crop((0, top, rotated.width, top + h))


def variants(image):
    im = flatten(image)
    if im.height > 1.28 * im.width:
        return [im.transpose(Image.Transpose.ROTATE_90), im.transpose(Image.Transpose.ROTATE_270)]
    sharp = ImageOps.autocontrast(resize(im).convert("L"), cutoff=1).filter(
        ImageFilter.UnsharpMask(1.6, 120, 2)
    )
    deskew = align(im)
    h = max(1, round(0.06 * deskew.height))
    padded = Image.fromarray(
        np.pad(np.asarray(deskew), ((h, h), (h * 2, h * 2), (0, 0)), mode="edge")
    )
    return [sharp.convert("RGB"), padded]


def reread(reader, image, observations):
    ar = observations[0]
    if not uncertain(ar, observations[1:]):
        return [dict(text="", confidence=0.0, skipped=True) for _ in range(2)]
    return reader.batch(variants(image))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", type=Path)
    parser.add_argument("source", type=Path)
    parser.add_argument("cache", type=Path)
    args = parser.parse_args()
    reader = SequenceReader(args.models, "ar")
    rows = rows_for(args.cache, ["ar", "ctc", "medium", "small"])
    paths = list(inputs(args.source))
    if len(paths) != len(rows):
        parser.error("Wrong input count")
    start = time.monotonic()
    attempted = 0
    with (args.cache / "detail.jsonl").open("x") as f, (args.cache / "axis.jsonl").open("x") as g:
        for start_at in range(0, len(paths), 64):
            indices = list(range(start_at, min(start_at + 64, len(paths))))
            group = []
            for i in indices:
                if digest(paths[i]) != rows[i][0]["sha256"]:
                    raise ValueError("Crop digest mismatch")
                if uncertain(rows[i][0], rows[i][1:]):
                    with Image.open(paths[i]) as im:
                        group.extend((i, v) for v in variants(im))
            records = {i: [] for i in indices}
            if group:
                reads = reader.batch([v for _, v in group])
                for (i, _), result in zip(group, reads, strict=True):
                    records[i].append(result)
            attempted += len(group)
            for i in indices:
                pair = records[i] or [dict(text="", confidence=0.0, skipped=True) for _ in range(2)]
                for out, r in zip((f, g), pair, strict=True):
                    out.write(
                        json.dumps(dict(r, sha256=rows[i][0]["sha256"]), allow_nan=False) + "\n"
                    )
            f.flush()
            g.flush()
            print(indices[-1] + 1, attempted, round(time.monotonic() - start, 2), flush=True)


if __name__ == "__main__":
    main()
