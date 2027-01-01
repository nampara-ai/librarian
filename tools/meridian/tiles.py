"""Inspect unresolved page tiles with bounded memory and independent line witnesses."""

import argparse
import json
import time
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

if __package__:
    from .capture import visible_tokens
    from .lines import visible
    from .selection import key
    from .sequence import SequenceReader
    from .spot import Spotter, rectify
    from .spot_run import transcript
else:
    from capture import visible_tokens
    from lines import visible
    from selection import key
    from sequence import SequenceReader
    from spot import Spotter, rectify
    from spot_run import transcript


def windows(width, height):
    """Include context on both sides of each vertical or horizontal split."""
    for i in range(2):
        for j in range(2):
            yield (
                int(j * width * 0.40),
                int(i * height * 0.40),
                round(width * (0.60 + 0.40 * j)),
                round(height * (0.60 + 0.40 * i)),
            )


def bounds(quad, w, h):
    x, y = np.maximum(np.floor(quad.min(0)), 0)
    r, b = np.minimum(np.ceil(quad.max(0)), (w, h))
    return list(map(int, (x, y, r, b)))


def duplicate(a, b):
    x, y, r, t = a
    X, Y, R, T = b
    area = max(0, min(r, R) - max(x, X)) * max(0, min(t, T) - max(y, Y))
    return area > 0.6 * min((r - x) * (t - y), (R - X) * (T - Y))


def adjudicate(a, b):
    if any(x.get("error") or x.get("unresolved") for x in (a, b)):
        return None
    if (
        key(a["text"])
        and key(a["text"]) == key(b["text"])
        and max(a["confidence"], b["confidence"]) >= 0.60
    ):
        return a
    if len(a["text"].strip()) >= 2 and a["confidence"] >= 0.84:
        return a
    if len(b["text"].strip()) >= 2 and b["confidence"] >= 0.95:
        return b
    return None


def inspect(image, spotter, sequence):
    """Keep strong words and visual agreements for review on the original composite."""
    image = visible(image)
    w, h = image.size
    meta = dict(windows=0, proposals=0, examined=0)
    if min(w, h) < 4 or all(lo == hi for lo, hi in image.getextrema()):
        meta["uniform_or_tiny"] = True
        return [], meta
    all_hits = []
    for left, top, right, bottom in windows(w, h):
        tile = visible(image.crop((left, top, right, bottom)))
        tile.thumbnail((1536, 1536), Image.Resampling.LANCZOS)
        frame = np.asarray(tile)
        regions = spotter.regions(frame)
        meta["windows"] += 1
        for quad, score in regions:
            original = quad * np.float32(
                [(right - left) / tile.width, (bottom - top) / tile.height]
            ) + np.float32([left, top])
            box = bounds(original, w, h)
            x, y, r, b = box
            if r - x < 3 or b - y < 3:
                continue
            all_hits.append((score, box, original))
    meta["proposals"] = len(all_hits)
    selected = []
    for score, box, quad in sorted(all_hits, key=lambda r: -r[0]):
        if any(duplicate(box, t[1]) for t in selected):
            continue
        selected.append((score, box, quad))
        if len(selected) == 20:
            break
    if not selected:
        return [], meta
    strips = []
    for _, box, quad in selected:
        part = visible(image.crop(box))
        strips.append(rectify(np.asarray(part), quad - np.float32(box[:2])))
    meta["examined"] = len(strips)
    ar = sequence.batch(strips)
    words = []
    for (score, box, _), candidate, strip in zip(selected, ar, strips, strict=True):
        second = spotter.reader.read(strip)
        decision = adjudicate(candidate, second)
        if decision is None:
            continue
        words.append(
            dict(
                text=decision["text"],
                box=box,
                confidence=decision["confidence"],
                source=decision["model"],
                detector_score=score,
                agreement=key(candidate["text"]) == key(second["text"]),
            )
        )
    words.sort(key=lambda r: (r["box"][1], r["box"][0]))
    words = visible_tokens(visible(image), words, meta)
    for i, word in enumerate(words):
        word["line"] = i
    return words, meta


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for n in ("source", "engines", "sequence", "raw", "output"):
        p.add_argument(n, type=Path)
    opt = p.parse_args()
    cv2.setNumThreads(1)
    spotter = Spotter(opt.engines / "det", opt.engines / "rec", 960)
    reader = SequenceReader(opt.sequence, "ar")
    root = opt.source.resolve()
    start = time.monotonic()
    attempted = answered = errors = 0
    with opt.raw.open() as f, opt.output.open("x") as out:
        for line in f:
            r = json.loads(line)
            if r["prediction"].strip() or r["words"]:
                out.write(line)
                continue
            path = (root / str(r["lane"]) / "images" / r["name"]).resolve()
            if not path.is_relative_to(root):
                raise ValueError("Unexpected image directory")
            attempted += 1
            try:
                with Image.open(path) as im:
                    words, meta = inspect(im, spotter, reader)
                r["tile_review"] = meta
                if words:
                    r.update(
                        status="read",
                        words=words,
                        prediction=transcript(words),
                        needs_review=True,
                        engines=["tile_review"],
                    )
                    answered += 1
            except Exception as exc:  # noqa: BLE001
                errors += 1
                r["tile_review"] = dict(error=type(exc).__name__)
            out.write(json.dumps(r, ensure_ascii=False, allow_nan=False) + "\n")
            if attempted % 5 == 0:
                print(attempted, answered, errors, round(time.monotonic() - start, 2), flush=True)
    print(attempted, answered, errors, round(time.monotonic() - start, 2), flush=True)


if __name__ == "__main__":
    main()
