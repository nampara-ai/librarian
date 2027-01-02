"""Reread unresolved print at higher resolution, with a bounded sideways pass."""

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
    from .spot import Spotter
    from .spot_run import transcript
else:
    from capture import visible_tokens
    from lines import visible
    from spot import Spotter
    from spot_run import transcript


def restore(item, width):
    """Back-project from the counterclockwise canvas into the original image."""
    x, y, r, b = item["box"]
    points = [[width - v, u] for u, v in item["polygon"]]
    return dict(item, box=[width - b, x, width - y, r], polygon=points)


def equalize(image):
    rgb = np.asarray(visible(image))
    lab = cv2.cvtColor(rgb, cv2.COLOR_RGB2LAB)
    lab[:, :, 0] = cv2.createCLAHE(clipLimit=2.0, tileGridSize=(8, 8)).apply(lab[:, :, 0])
    return Image.fromarray(cv2.cvtColor(lab, cv2.COLOR_LAB2RGB))


def rescue(image, detector):
    rgb = visible(image)
    log = dict(passes=[], needs_review=True)
    if all(lo == hi for lo, hi in rgb.getextrema()):
        log["uniform"] = True
        return [], log
    if rgb.width * rgb.height > 16000000:
        log["limit"] = "pixels"
        return [], log
    contrast = equalize(rgb)
    for turned in [False, True]:
        trial = contrast.transpose(Image.Transpose.ROTATE_90) if turned else contrast
        try:
            hits, meta = detector.page(trial)
            if turned:
                hits = [restore(w, rgb.width) for w in hits]
            accepted = []
            for w in hits:
                box = list(map(round, w["box"]))
                if box[0] >= box[2] or box[1] >= box[3] or not w["text"].strip():
                    continue
                if w["confidence"] < 0.6 or (
                    len(w["text"].strip()) == 1 and w["confidence"] < 0.82
                ):
                    continue
                accepted.append(dict(w, box=box))
            words = visible_tokens(rgb, accepted, log)
            log["passes"].append(dict(meta, turn=90 if turned else 0, accepted=len(words)))
            if words:
                return words, log
        except Exception as exc:  # noqa: BLE001
            log["passes"].append(dict(turn=90 if turned else 0, error=type(exc).__name__))
    return [], log


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "engines", "raw", "output"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--shards", type=int, default=1)
    parser.add_argument("--shard", type=int, default=0)
    opt = parser.parse_args()
    if not 0 <= opt.shard < opt.shards:
        parser.error("Invalid shard")
    detector = Spotter(opt.engines / "det", opt.engines / "rec", 1344)
    attempted = returned = n = 0
    start = time.monotonic()
    root = opt.source.resolve()
    with opt.raw.open() as src, opt.output.open("x") as dst:
        for line in src:
            r = json.loads(line)
            if r["prediction"].strip() or r["words"]:
                if opt.shard == 0:
                    dst.write(line.rstrip("\n") + "\n")
                continue
            n += 1
            if (n - 1) % opt.shards != opt.shard:
                continue
            attempted += 1
            path = (root / str(r["lane"]) / "images" / r["name"]).resolve()
            if not path.is_relative_to(root):
                raise ValueError("Image outside the source directory")
            try:
                with Image.open(path) as im:
                    words, log = rescue(im, detector)
                r["rescue"] = log
                if words:
                    r.update(
                        words=words,
                        prediction=transcript(words),
                        needs_review=True,
                        status="read",
                        engines=["local_ctc_review"],
                    )
                    returned += 1
            except Exception as exc:  # noqa: BLE001
                r["rescue"] = dict(error=type(exc).__name__)
            dst.write(json.dumps(r, ensure_ascii=False, allow_nan=False) + "\n")
            if attempted % 10 == 0:
                dst.flush()
                print(attempted, returned, round(time.monotonic() - start, 2), flush=True)
    print(attempted, returned, round(time.monotonic() - start, 2), flush=True)


if __name__ == "__main__":
    main()
