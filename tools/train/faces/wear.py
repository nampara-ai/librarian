"""Make scans of printed pages: turned, blurred, thinned, thickened, speckled.

usage: wear.py PAGE.png... --out FOLDER [--clean]

Writes FOLDER/PAGE.pdf with one image on a page of the same size, and
FOLDER/PAGE.json with the words moved to where they are after the turn. With
--clean the image is only made smaller.
"""
import argparse
import io
import json
import math
import random
from pathlib import Path

import cv2
import numpy as np
from PIL import Image


def worn(image, draw):
    dots = draw.choice([150, 200, 200, 200, 240, 300, 300])
    turn = draw.choice([0, 0, draw.uniform(-0.7, 0.7)])
    rows, cols = image.shape
    noise = np.random.default_rng(draw.randrange(1 << 30))
    if turn:
        matrix = cv2.getRotationMatrix2D((cols / 2, rows / 2), turn, 1)
        image = cv2.warpAffine(image, matrix, (cols, rows), flags=cv2.INTER_CUBIC, borderValue=255)
    kernel = cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (3, 3))
    way = draw.random()
    if way < 0.12:
        image = cv2.erode(image, kernel)  # more ink
    elif way < 0.24:
        image = cv2.dilate(image, kernel)  # less ink
    image = cv2.resize(image, None, fx=dots / 300, fy=dots / 300, interpolation=cv2.INTER_AREA).astype(np.float32)
    if draw.random() < 0.5:
        image = cv2.GaussianBlur(image, (0, 0), draw.uniform(0.3, 1.1) * dots / 200)
    ink, paper = draw.uniform(0, 70), draw.uniform(215, 255)
    image = ink + image * (paper - ink) / 255
    if draw.random() < 0.3:
        image *= np.linspace(1, draw.uniform(0.8, 1), image.shape[1], dtype=np.float32)[None, :]
    if draw.random() < 0.6:
        image += noise.normal(0, draw.uniform(1, 14), image.shape)
    image = np.clip(image, 0, 255).astype(np.uint8)
    if draw.random() < 0.3:
        level = ink + (paper - ink) * draw.uniform(0.4, 0.7)
        image = np.where(image > level, 255, 0).astype(np.uint8)
        if draw.random() < 0.5:
            image[noise.random(image.shape) < draw.uniform(0, 0.002)] = 0
    elif draw.random() < 0.7:
        data = io.BytesIO()
        Image.fromarray(image).save(data, "JPEG", quality=draw.randrange(30, 92))
        image = np.array(Image.open(data))
    return image, dots, turn


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("pages", nargs="+", type=Path)
    options.add_argument("--out", type=Path, required=True)
    options.add_argument("--clean", action="store_true")
    options = options.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    for path in options.pages:
        image = cv2.imread(str(path), cv2.IMREAD_GRAYSCALE)
        width, height = image.shape[1] * 72 / 300, image.shape[0] * 72 / 300
        if options.clean:
            image, dots, turn = cv2.resize(image, None, fx=2 / 3, fy=2 / 3, interpolation=cv2.INTER_AREA), 200, 0
        else:
            image, dots, turn = worn(image, random.Random(path.stem))
        words = json.loads(path.with_suffix(".json").read_text(encoding="utf-8"))
        sin, cos = math.sin(math.radians(turn)), math.cos(math.radians(turn))
        for word in words:
            x, y = word[1] + word[3] / 2 - width / 2, word[2] + word[4] / 2 - height / 2
            word[1] = round(x * cos + y * sin + width / 2 - word[3] / 2, 2)
            word[2] = round(y * cos - x * sin + height / 2 - word[4] / 2, 2)
        Image.fromarray(image).save(options.out / f"{path.stem}.pdf", resolution=dots)
        (options.out / f"{path.stem}.json").write_text(json.dumps(words), encoding="utf-8")


if __name__ == "__main__":
    main()
