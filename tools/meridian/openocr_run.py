"""OpenOCRv2 core image preparation and unmodified Librarian command runner."""

import argparse
import concurrent.futures as cf
import hashlib
import io
import json
import os
import re
import shutil
import subprocess
import time
from pathlib import Path

from PIL import Image

REVISION = "d1f1c6737b41e16e4cc7c97c3f5f90b636d17371"


def prepare(dataset, root, lanes):
    import pyarrow.parquet as pq

    fields = ["sample_id", "benchmark_id", "subset", "question", "image_sha256"]
    table = pq.read_table(dataset / "data/core_annotations/test.parquet", columns=fields)
    records = {(r["benchmark_id"], r["sample_id"]): r for r in table.to_pylist()}
    assert len(records) == len(table) == 9143
    seen = set()
    for lane in range(lanes):
        (root / str(lane) / "images").mkdir(parents=True, exist_ok=True)
    index = []
    for shard in sorted((dataset / "data/core_images/images").glob("*.parquet")):
        columns = [
            "image",
            "width",
            "height",
            "image_sha256",
            "benchmark_id",
            "sample_id",
            "subset",
        ]
        for batch in pq.ParquetFile(shard).iter_batches(batch_size=8, columns=columns):
            for item in batch.to_pylist():
                key = item["benchmark_id"], item["sample_id"]
                row = records[key].copy()
                data = item["image"]["bytes"]
                assert key not in seen and row["subset"] == item["subset"]
                assert (
                    hashlib.sha256(data).hexdigest() == row["image_sha256"] == item["image_sha256"]
                )
                seen.add(key)
                row["cropped"] = False
                image = Image.open(io.BytesIO(data))
                assert image.size == (item["width"], item["height"])
                ext = {"JPEG": "jpg", "PNG": "png"}.get(image.format)
                if row["subset"] == "region_recognition_en":
                    match = re.search(r"\[([\d, ]+)\]", row["question"])
                    coords = list(map(int, match.group(1).split(",")))
                    box = [round(n * d / 1000) for n, d in zip(coords, image.size * 2, strict=True)]
                    image = image.crop(box)
                    row.update(cropped=True, crop_box=box)
                    ext = None
                if ext is None:
                    buf = io.BytesIO()
                    image.save(buf, format="PNG", compress_level=1)
                    data, ext = buf.getvalue(), "png"
                lane = len(index) % lanes
                stem = hashlib.sha256(json.dumps(key).encode()).hexdigest()[:20]
                name = f"{stem}.{ext}"
                row.update(width=image.width, height=image.height, name=name, lane=lane)
                (root / str(lane) / "images" / name).write_bytes(data)
                index.append(row)
        print(shard.name, len(index), flush=True)
    assert len({r["name"] for r in index}) == len(records)
    (root / "index.json").write_text(json.dumps(index))


def run(root, stock, library, pdfium, lanes):
    def invoke(lane):
        path = root / str(lane)
        args = [
            str(stock),
            "--library",
            str(library),
            "parse",
            str(path / "images"),
            "--ocr=standard",
            "--plain",
            "--words",
            "--furniture",
            "--jobs",
            "1",
            "--create-output",
            "-o",
            str(path / "outputs"),
            "--json",
        ]
        if pdfium:
            args += ["--pdfium", str(pdfium)]
        if hasattr(os, "sched_getaffinity"):
            cpus = sorted(os.sched_getaffinity(0))
            args = ["taskset", "-c", str(cpus[lane % len(cpus)])] + args
        env = dict(os.environ, OMP_THREAD_LIMIT="1", OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1")
        start = time.time()
        with (path / "log").open("a") as out, (path / "error").open("a") as err:
            code = subprocess.run(args, stdout=out, stderr=err, env=env).returncode
        print(lane, code, time.time() - start, flush=True)

    with cf.ThreadPoolExecutor(lanes) as pool:
        list(pool.map(invoke, range(lanes)))


def read(row, path):
    stem = Path(row["name"]).stem
    base = path / "outputs"
    layout = json.loads((base / (stem + ".layout.json")).read_text())
    summary = layout["summary"]
    (page,) = layout["pages"]
    sx = row["width"] / page["width"]
    sy = row["height"] / page["height"]
    words = []
    for w in page["words"]:
        b = w["bbox"]
        box = [b["x"] * sx, b["y"] * sy, (b["x"] + b["w"]) * sx, (b["y"] + b["h"]) * sy]
        words.append(
            dict(text=w["text"], box=box, line=w.get("line"), confidence=w.get("confidence"))
        )
    text = (base / (stem + ".md")).read_text().strip()
    return dict(
        row,
        status=summary["status"],
        prediction=text,
        words=words,
        engines=summary["engines"],
        unread=summary.get("unread_pages", []),
        timing_ms=summary["timing_ms"]["total"],
    )


def retry_changed(root, stock, library, pdfium):
    """One isolated retry for input change receipts, gated on the original image digest."""
    index = {r["name"]: r for r in json.loads((root / "index.json").read_text())}
    retry = root / "retry"
    images = retry / "0" / "images"
    cases = []
    for log in root.glob("[0-9]*/log"):
        for line in log.read_text().splitlines():
            if "changed during parsing" not in line:
                continue
            receipt = json.loads(line)
            if receipt.get("status") != "failed":
                continue
            name = Path(receipt["source"]).name
            row = index[name]
            if row["cropped"]:
                raise ValueError("retry requires source verification")
            path = log.parent / "images" / name
            if hashlib.sha256(path.read_bytes()).hexdigest() != row["image_sha256"]:
                raise ValueError("source mismatch")
            images.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, images / name)
            cases.append(row)
    if cases:
        (retry / "index.json").write_text(json.dumps(cases))
        run(retry, stock, library, pdfium, 1)


def collect(root, partial):
    count = 0
    with (root / ("partial.jsonl" if partial else "raw.jsonl")).open("w") as out:
        for row in json.loads((root / "index.json").read_text()):
            path = root / str(row["lane"])
            try:
                result = read(row, path)
            except FileNotFoundError:
                if partial:
                    continue
                if (root / "retry" / "index.json").exists() and row in json.loads(
                    (root / "retry" / "index.json").read_text()
                ):
                    try:
                        result = read(row, root / "retry" / "0")
                    except FileNotFoundError:
                        result = dict(row, status="missing", prediction="", words=[])
                    result["retry"] = "verified_input_change"
                else:
                    result = dict(row, status="missing", prediction="", words=[])
            out.write(json.dumps(result, ensure_ascii=False) + "\n")
            count += 1
    print("Collected", count)


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=("prepare", "run", "collect", "partial", "retry-changed"))
    p.add_argument("work", type=Path)
    p.add_argument("--dataset", type=Path)
    p.add_argument("--stock", type=Path)
    p.add_argument("--library", type=Path)
    p.add_argument("--pdfium", type=Path)
    p.add_argument("--lanes", type=int, default=8)
    a = p.parse_args()
    if a.action == "prepare":
        prepare(a.dataset, a.work, a.lanes)
    elif a.action == "retry-changed":
        retry_changed(a.work.resolve(), a.stock.resolve(), a.library.resolve(), a.pdfium)
    elif a.action == "run":
        run(a.work.resolve(), a.stock.resolve(), a.library.resolve(), a.pdfium, a.lanes)
    else:
        collect(a.work, a.action == "partial")
