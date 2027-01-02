"""Build the Colab input bundle from frozen TextOCR captures and Meridian votes."""

import hashlib
import json
import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from selection import fit, key, pick, rows_for, transcript, valid  # noqa: E402

READERS = ["ar", "ctc", "medium", "small", "detail", "axis"]
MISSES = "74c4142a9a28bfdc3117e5e9de6110a491f9617937fb33dbf38bf148726ccc19"
NOTICE = """Meridian | TextOCR scene-word experiment

TextOCR v0.1 train annotations by Amanpreet Singh, Guan Pang, Mandy Toh,
Jing Huang, Wojciech Galuba and Tal Hassner, CVPR 2021.
https://textvqa.org/textocr/dataset/
https://creativecommons.org/licenses/by/4.0/

For each source photo see credits.json, keyed by photo in records.json.
Credits include each author's name, title, Flickr link, profile and license.
https://creativecommons.org/licenses/by/2.0/
Photos selected through TextVQA and the Open Images credit catalogue.
https://storage.googleapis.com/openimages/2018_04/train/train-images-boxable-with-rotation.csv
Changes include selecting annotations, trimming outer whitespace, integer
bounding-box cropping and RGB PNG conversion. No endorsement is implied.
Carry this notice and the corresponding record and credits with any copies.

The first 900 development and 300 validation crops reproduce the earlier
Meridian experiment. The next 200 come from 52 additional photos. All
three samples use TextOCR train. Pretraining overlap is unknown. These
are scene-word diagnostics. OpenOCRv2-Eval answers are excluded.
Frozen Meridian source at https://github.com/nampara-ai/librarian/tree/fdae534fbfb53e705bf1f03f6ec6f4da9bcc903d/tools/meridian
Readers in order are OpenOCRv2 AR and CTC, PP-OCRv6 medium and small,
then the two conditional views detail and axis. Omitted views are empty.
"""


def sha(data):
    return hashlib.sha256(data).hexdigest()


def dump(z, path, data):
    if not isinstance(data, bytes):
        data = json.dumps(data, ensure_ascii=False, allow_nan=False, sort_keys=True).encode()
    z.writestr(ZipInfo(path), data, compress_type=ZIP_DEFLATED, compresslevel=6)


def build(root, target):
    prior = root / "scene-dev"
    fresh = root / "fresh"
    credits = {}
    for folder in (prior, fresh):
        credits.update(json.loads((folder / "attribution.json").read_text())["credits"])
    assert len(credits) == 360
    seen = set()
    records = []
    with ZipFile(target, "w") as z:
        dump(z, "NOTICE.txt", NOTICE.encode())
        dump(z, "credits.json", credits)
        dump(z, "fresh-freeze.json", (fresh / "freeze.json").read_bytes())
        for split, count in (("dev", 900), ("validation", 300), ("fresh", 200)):
            folder = fresh if split == "fresh" else prior
            labels = [json.loads(s) for s in (folder / f"{split}.jsonl").read_text().splitlines()]
            votes = rows_for(root / "linecache" / split, READERS)
            assert len(labels) == len(votes) == count
            if split == "dev":
                folds = [int(sha(r["source_sha256"].encode())[:8], 16) % 5 for r in labels]
                weights = {}
                for fold in range(5):
                    train = [i for i, f in enumerate(folds) if f != fold]
                    weights[fold] = fit(
                        [votes[i] for i in train], [labels[i]["text"] for i in train]
                    )
                full = fit(votes, [r["text"] for r in labels])
            gold = {}
            missed = []
            for i, (r, row) in enumerate(zip(labels, votes, strict=True)):
                fold = folds[i] if split == "dev" else -1
                chosen = pick(row, weights[fold] if fold >= 0 else full)
                photo = r["source_openimages_id"]
                assert credits[photo]["License"] == "https://creativecommons.org/licenses/by/2.0/"
                uid = r["textocr_annotation_id"]
                gold[uid] = r["text"]
                data = Path(r["image"]).read_bytes()
                digest = sha(data)
                assert digest == r["image_sha256"] == row[0]["sha256"]
                if digest not in seen:
                    dump(z, f"images/{digest}.png", data)
                    seen.add(digest)
                views = [[transcript(v), float(v["confidence"]) if valid(v) else 0] for v in row]
                records.append(
                    dict(
                        id=uid,
                        photo=photo,
                        source=r["source_sha256"],
                        box=r["source_box_xyxy"],
                        sha=digest,
                        pixels=r["pixel_sha256"],
                        split=split,
                        fold=fold,
                        views=views,
                        chosen=chosen,
                    )
                )
                if split == "dev" and all(key(t) != key(gold[uid]) for t, _ in views):
                    missed.append(uid)
            if split == "dev":
                assert len(missed) == 122 and sha(("\n".join(missed) + "\n").encode()) == MISSES
            dump(z, split + "-labels.json", gold)
            print(split, len(gold), len(set(r["source_sha256"] for r in labels)))
        dump(z, "records.json", records)
    print(target, sha(target.read_bytes()), target.stat().st_size)


if __name__ == "__main__":
    build(Path(sys.argv[1]), Path(sys.argv[2]))
