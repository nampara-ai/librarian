"""Download photographed invoices and receipts of Portugal with their values
(Francisco-Cruz/InvoicesReceiptsPT, Apache-2.0), in the order of a hash of their names,
one request at a time.
usage: photos_get.py N      writes data/photos/img and data/photos/ann"""
import hashlib
import json
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

OUT = Path("data/photos")
HUB = "https://huggingface.co/"
FILES = HUB + "datasets/Francisco-Cruz/InvoicesReceiptsPT/resolve/main/"


def fetch(url):
    for _ in range(12):
        try:
            with urllib.request.urlopen(url, timeout=90) as answer:
                return answer.read()
        except urllib.error.HTTPError as error:
            if error.code != 429:
                raise
            time.sleep(int(error.headers.get("Retry-After") or 60) + 5)
    raise OSError(url)


def main():
    for part in ("img", "ann"):
        (OUT / part).mkdir(parents=True, exist_ok=True)
    index = json.loads(fetch(HUB + "api/datasets/Francisco-Cruz/InvoicesReceiptsPT"))
    names = [entry["rfilename"] for entry in index["siblings"]]
    values = {Path(name).stem for name in names if name.startswith("2_")}
    photos = [n for n in names if n.startswith("1_") and Path(n).stem in values]
    photos.sort(key=lambda name: hashlib.sha256(name.encode()).hexdigest())
    for name in photos[: int(sys.argv[1])]:
        stem = Path(name).stem
        for url, target in (
            (FILES + f"2_Annotations_Json/{stem}.txt", OUT / "ann" / f"{stem}.txt"),
            (FILES + name, OUT / "img" / Path(name).name),
        ):
            if not target.exists():
                target.write_bytes(fetch(url))
                time.sleep(0.6)


if __name__ == "__main__":
    main()
