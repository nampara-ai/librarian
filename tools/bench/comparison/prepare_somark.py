"""Prepare a locked external diagnostic. Run in a private scratch directory.

Attribution: SoMark, DocParsingBench (2026), ODC-BY.
https://huggingface.co/datasets/SoMarkAI/DocParsingBench
Python 3.12, Pillow 13.0.0, curl. Keep the cache, labels and PDFs private.
"""
import argparse
import concurrent.futures
import hashlib
import json
import os
import subprocess
import tempfile
import zlib
from pathlib import Path

from PIL import Image

SOURCE = "SoMarkAI/DocParsingBench"
REV = "907ca67e0dce06cf2bfcc51b3335b0b3b1f3e3f7"
INDEX_SHA = "fb971eaca72de106b93038526ed37706e05442a3a4ef00cbcf3555ac16bf1d22"
STRATA = (
    "legal_contract", "legal_standard", "legal_legal_provision",
    "finance_financial_report", "finance_research_report",
    "manufacturing_form_receipt", "manufacturing_operation_sop",
    "research_patent", "education_scanned", "education_english",
)
COUNT = 8


def sha(data):
    return hashlib.sha256(data).hexdigest()


def get(url):
    return subprocess.check_output([
        "curl", "--fail", "--silent", "--show-error", "--location",
        "--retry", "3", "--max-time", "90", url,
    ])


def items(cache):
    path = cache / "index.json"
    if not path.exists():
        path.write_bytes(get(f"https://huggingface.co/api/datasets/{SOURCE}/revision/{REV}?blobs=true"))
    meta = json.loads(path.read_bytes())
    rows = sorted((r["rfilename"], r["size"], r.get("lfs", {}).get("sha256", r["blobId"]))
                  for r in meta["siblings"] if r["rfilename"].startswith(("images/", "markdowns/")))
    if meta["sha"] != REV or sha(json.dumps(rows, separators=(",", ":")).encode()) != INDEX_SHA:
        raise ValueError("Upstream file manifest changed")
    return {f: (size, digest) for f, size, digest in rows}


def choose(index):
    names = {Path(f).stem: f for f in index if f.startswith("images/")}
    selected = []
    for group in STRATA:
        group_ids = [k for k in names if k.rsplit("_", 1)[0] == group]
        for k in sorted(group_ids, key=lambda s: sha(("librarian-sm1/" + s).encode()))[:COUNT]:
            selected.append((group, names[k], f"markdowns/{k}.md"))
    if len(selected) != COUNT * len(STRATA):
        raise ValueError("Missing stratum")
    return selected


def fetch(cache, index, name):
    size, digest = index[name]
    path = cache / digest
    if not path.exists():
        raw = get(f"https://huggingface.co/datasets/{SOURCE}/resolve/{REV}/{name}")
    else:
        raw = path.read_bytes()
    # Non-LFS objects use the Git blob identifier from the pinned file index.
    actual = sha(raw) if len(digest) == 64 else hashlib.sha1(
        f"blob {len(raw)}\0".encode() + raw, usedforsecurity=False).hexdigest()
    if len(raw) != size or actual != digest:
        raise ValueError("File differs from pinned source")
    if not path.exists():
        path.write_bytes(raw)
    return path


def image_pdf(path):
    """One raster, 595 x 842 point maximum, preserve aspect and pixel count."""
    with Image.open(path) as image:
        rgba = image.convert("RGBA")
        rgb = Image.new("RGB", rgba.size, "white")
        rgb.paste(rgba, mask=rgba.getchannel("A"))
    x, y = rgb.size
    scale = min(595 / x, 842 / y)
    w, h = f"{x * scale:.4f}", f"{y * scale:.4f}"
    stream = f"q {w} 0 0 {h} 0 0 cm /I Do Q".encode()
    pixels = zlib.compress(rgb.tobytes(), 3)
    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
        (f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] "
         "/Resources << /XObject << /I 4 0 R >> >> /Contents 5 0 R >>").encode(),
        (f"<< /Type /XObject /Subtype /Image /Width {x} /Height {y} "
         "/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode "
         f"/Length {len(pixels)} >>\nstream\n").encode() + pixels + b"\nendstream",
        f"<< /Length {len(stream)} >>\nstream\n".encode() + stream + b"\nendstream",
    ]
    doc = bytearray(b"%PDF-1.4\n%\xff\xff\xff\xff\n")
    xref = bytearray(b"xref\n0 6\n0000000000 65535 f \n")
    for i, obj in enumerate(objects, 1):
        xref.extend(f"{len(doc):010d} 00000 n \n".encode())
        doc.extend(f"{i} 0 obj\n".encode() + obj + b"\nendobj\n")
    offset = len(doc)
    doc.extend(xref)
    doc.extend(f"trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{offset}\n%%EOF\n".encode())
    return doc


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--cache", type=Path, default=Path("source"))
    ap.add_argument("--out", type=Path, default=Path("sample"))
    args = ap.parse_args()
    if args.out.exists() or args.out.is_symlink():
        ap.error("Choose a fresh output folder")
    os.umask(0o077)
    args.cache.mkdir(parents=True, exist_ok=True)
    index = items(args.cache)
    rows = choose(index)
    files = [f for _, image, label in rows for f in (image, label)]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        paths = dict(zip(files, pool.map(lambda f: fetch(args.cache, index, f), files), strict=True))
    args.out.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=args.out.parent) as temp:
        work = Path(temp) / "sample"
        (work / "pdfs").mkdir(parents=True)
        (work / "labels").mkdir()
        records = []
        for i, (group, image, label) in enumerate(rows):
            key = f"s{i:03d}"
            pdf = image_pdf(paths[image])
            ground = paths[label].read_bytes()
            (work / "pdfs" / f"{key}.pdf").write_bytes(pdf)
            (work / "labels" / f"{key}.md").write_bytes(ground)
            records.append(dict(key=key, group=group, image_sha256=sha(paths[image].read_bytes()),
                                pdf_sha256=sha(pdf), label_sha256=sha(ground)))
        if len({r["pdf_sha256"] for r in records}) != len(records):
            raise ValueError("Duplicate raster page")
        payload = json.dumps(dict(source=SOURCE, revision=REV, records=records),
                             sort_keys=True, indent=2).encode() + b"\n"
        (work / "manifest.json").write_bytes(payload)
        work.rename(args.out)
        print(json.dumps(dict(pages=len(records), manifest_sha256=sha(payload))))


if __name__ == "__main__":
    main()
