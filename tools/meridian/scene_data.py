"""Rebuild a TextOCR v0.1 train subset from official photo and annotation bytes.

Tested on Python 3.12 and Pillow 13.0.0. Run with curl available on PATH.
python scene_data.py /path/to/stockeval/index.json /path/to/scene --credits
Use an external data directory. Inputs downloaded by the script total 448 MB.
The optional source credit download adds 639 MB. No benchmark labels are used.
Data source https://textvqa.org/textocr/dataset/ (Singh et al., CVPR 2021,
CC BY 4.0, https://creativecommons.org/licenses/by/4.0/). Open Images photo
attribution is separate. Each selected original has CC BY 2.0 in the source
CSV. Preserve attribution.json and TextOCR attribution with derivative crops.
Each PNG is an axis-aligned, RGB, unscaled crop. Splits group by original photo.
Only printable ASCII word labels containing at least one digit or letter are kept.
This is a custom development split. It is unsuitable for a TextOCR test claim.
The exclusion check compares SHA-256 of complete source JPEGs and saved PNGs.
Re-encodings and alternate crops can evade an exact-byte duplicate check.
"""

import argparse
import csv
import io
import json
import mmap
import re
import struct
import subprocess
import zlib
from collections import defaultdict
from hashlib import sha256
from math import ceil, floor
from pathlib import Path

from PIL import Image
from PIL import __version__ as pillow_version

ROOT: Path
BASE = "https://dl.fbaipublicfiles.com/textvqa/"
SOURCE = {
    "credits.csv": (
        "https://storage.googleapis.com/openimages/2018_04/train/train-images-boxable-with-rotation.csv",
        638407721,
        "05f3d68dbbb03728d1a37e51479f4f35c062b871e1a6cae8c4cefbe0e0c80ed0",
    ),
    "train.json": (
        BASE + "data/textocr/TextOCR_0.1_train.json",
        279887401,
        "5bac8303c5999a3ddf630efde8ac9743b4461be6022b193a1075df90fbd2ce0c",
    ),
    "images.part": (
        BASE + "images/train_val_images.zip",
        167772160,
        "65021d1ef683ff46d2e6eed94bad1a8de19c3db81533932112566a90aad497c9",
    ),
}
LIMITS = {"dev": 900, "validation": 300}


def fetch(name):
    path = ROOT / name
    url, size, digest = SOURCE[name]
    if not path.exists():
        temp = ROOT / (name + ".tmp")
        args = ["curl", "-fsSL", "--max-filesize", str(size), "-o", str(temp)]
        if name == "images.part":
            args += ["--range", f"0-{size - 1}"]
        subprocess.run([*args, url], check=True)
        temp.rename(path)
    check = sha256()
    with path.open("rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            check.update(block)
    if path.stat().st_size != size or check.hexdigest() != digest:
        raise ValueError(f"Unexpected bytes: {path}")
    return path


def photos(path):
    """Read complete ZIP local entries in a fixed prefix. Verify each payload."""
    with path.open("rb") as stream:
        while len(header := stream.read(30)) == 30:
            signature, _, flags, method, _, _, crc, length, size, n, extra = struct.unpack(
                "<4s5H3I2H", header
            )
            if signature != b"PK\x03\x04" or flags or method not in (0, 8):
                raise ValueError("Unexpected archive structure")
            name = stream.read(n).decode("ascii")
            stream.read(extra)
            data = stream.read(length)
            if len(data) != length:
                break
            payload = zlib.decompress(data, -15) if method == 8 else data
            if len(payload) != size or zlib.crc32(payload) != crc:
                raise ValueError(name)
            if name.endswith(".jpg"):
                yield Path(name).stem, payload


def annotations(path, available):
    """Read records for the supplied photo IDs in the byte-pinned annotation file."""
    output = defaultdict(list)
    with (
        path.open("rb") as f,
        mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data,
    ):
        images = json.loads(data[: data.find(b', "anns":')] + b"}")["imgs"]
        available = {
            identifier.encode("ascii")
            for identifier in available
            if images.get(identifier, {}).get("set") == "train"
        }
        decoder = json.JSONDecoder()
        for m in re.finditer(rb'\{"id": "([a-f0-9]{16})_[0-9]+", "image_id": ', data):
            if m[1] in available:
                row, _ = decoder.raw_decode(
                    data[m.start() : m.start() + 8192].decode("utf-8", "ignore")
                )
                key = row["image_id"]
                if key.encode("ascii") != m[1]:
                    raise ValueError("Invalid annotation ID")
                output[key].append(row)
    return images, output


def choose(identifier):
    # Partition by parent photograph before selecting words.
    return "validation" if sha256(identifier.encode()).digest()[0] < 64 else "dev"


def build(index):
    originals = fetch("images.part")
    available = {key for key, _ in photos(originals)}
    metadata, labels = annotations(fetch("train.json"), available)
    withheld = {row["image_sha256"] for row in json.loads(index.read_bytes())}
    if not withheld:
        raise ValueError("Source image hash inventory is empty")
    print(
        f"Found {len(available)} complete photos, {len(labels)} with training labels",
        flush=True,
    )
    rows = {key: [] for key in LIMITS}
    counters = defaultdict(int)
    seen, encoded, pixels = set(), set(), set()
    directory = ROOT / "crops"
    directory.mkdir(exist_ok=True)
    for key, payload in photos(originals):
        if key not in labels:
            continue
        digest = sha256(payload).hexdigest()
        if digest in withheld:
            counters["withheld_photo_matches"] += 1
            continue
        if digest in seen:
            counters["repeat_photos"] += 1
            continue
        seen.add(digest)
        split = choose(key)
        if len(rows[split]) >= LIMITS[split]:
            continue
        photo = Image.open(io.BytesIO(payload))
        width, height = photo.size
        info = metadata[key]
        if (width, height) != (info["width"], info["height"]):
            raise ValueError(f"Dimension mismatch for {key}")
        remaining = min(5, LIMITS[split] - len(rows[split]))
        for row in sorted(labels[key], key=lambda r: sha256(r["id"].encode()).digest()):
            text = row["utf8_string"].strip()
            if not re.fullmatch(r"[!-~]{1,32}", text) or not any(c.isalnum() for c in text):
                continue
            x, y, w, h = row["bbox"]
            box = [
                max(0, floor(x)),
                max(0, floor(y)),
                min(width, ceil(x + w)),
                min(height, ceil(y + h)),
            ]
            if box[2] - box[0] < 4 or box[3] - box[1] < 6:
                continue
            crop = photo.crop(box).convert("RGB")
            crop.info.clear()
            stream = io.BytesIO()
            crop.save(stream, format="PNG")
            content = stream.getvalue()
            byte_hash = sha256(content).hexdigest()
            pixel_hash = sha256(struct.pack("<II", *crop.size) + crop.tobytes()).hexdigest()
            if byte_hash in withheld:
                counters["withheld_crop_matches"] += 1
                continue
            if byte_hash in encoded or pixel_hash in pixels:
                counters["repeat_crops"] += 1
                continue
            encoded.add(byte_hash)
            pixels.add(pixel_hash)
            path = directory / (row["id"] + ".png")
            path.write_bytes(content)
            rows[split].append(
                {
                    "image": str(path),
                    "text": text,
                    "image_sha256": byte_hash,
                    "source_sha256": digest,
                    "source_openimages_id": key,
                    "textocr_annotation_id": row["id"],
                    "source_box_xyxy": box,
                    "pixel_sha256": pixel_hash,
                }
            )
            remaining -= 1
            if remaining == 0:
                break
    for split, records in rows.items():
        if len(records) != LIMITS[split]:
            raise ValueError((split, len(records)))
        path = ROOT / (split + ".jsonl")
        with path.open("w", encoding="utf-8") as f:
            for row in records:
                f.write(json.dumps(row, separators=(",", ":")) + "\n")
        print(split, len(records), len({i["source_sha256"] for i in records}), flush=True)
    print(dict(counters), len(withheld), pillow_version, flush=True)


def attribution():
    ids = set()
    for name in LIMITS:
        with (ROOT / (name + ".jsonl")).open() as f:
            ids.update(json.loads(line)["source_openimages_id"] for line in f)
    fields = ["OriginalLandingURL", "License", "AuthorProfileURL", "Author", "Title"]
    credits = {}
    wanted = {key.encode("ascii") for key in ids}
    with fetch("credits.csv").open("rb") as f:
        header = next(f).decode("utf-8").strip().split(",")
        for line in f:
            if line[:16] in wanted and line[16:17] == b",":
                row = dict(zip(header, next(csv.reader([line.decode("utf-8")])), strict=True))
                credits[row["ImageID"]] = {k: row[k] for k in fields}
    print("Open Images attribution", len(credits), "of", len(ids), flush=True)
    print("Licenses", sorted({row["License"] for row in credits.values()}), flush=True)
    if set(credits) != ids or any(
        credit["License"] != "https://creativecommons.org/licenses/by/2.0/"
        for credit in credits.values()
    ):
        raise ValueError("Review missing or unexpected photo credits")
    with (ROOT / "attribution.json").open("w", encoding="utf-8") as f:
        json.dump(
            {"credits": credits, "unmatched": sorted(ids - set(credits))},
            f,
            indent=2,
            ensure_ascii=False,
        )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("index", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--credits", action="store_true")
    args = p.parse_args()
    ROOT = args.output.resolve()
    ROOT.mkdir(parents=True, exist_ok=True)
    build(args.index)
    if args.credits:
        attribution()
