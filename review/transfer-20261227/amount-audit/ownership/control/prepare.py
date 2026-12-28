"""Rebuild the unmodified-source controls using the two pinned data files."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

import fitz

BASE = Path(__file__).resolve().parent
MANIFEST = "53d77b5ed67f989e3fc00a5b32a65c6447c373d066a54aaffdeb86d4b891e91e"
TRUTH = "c41eaddca964e24ec8330a0a4f96a8123c3a501a963036984130575117050a03"


def digest(data):
    return sha256(data).hexdigest()


def load(name, expected_hash):
    raw = (BASE / name).read_bytes()
    if digest(raw) != expected_hash:
        raise ValueError(f"Changed data file {name}")
    return json.loads(raw)


def source(s, directory):
    path = directory / (s["id"] + ".pdf")
    raw = path.read_bytes() if path.exists() else subprocess.check_output([
        "curl", "-qfsSL", "--proto", "=https", "--proto-redir", "=https",
        "--max-time", "45", "--max-filesize", "3500000", "--retry", "2", s["url"]
    ])
    if digest(raw) != s["sha256"] or len(raw) != s["size"]:
        raise ValueError(f"Publisher file changed for {s['id']}")
    if not path.exists():
        path.write_bytes(raw)
    return path


def check_page(page, labels):
    words = page.get_text("words")
    for cell in labels:
        x0, y0, x1, y1 = cell["rect"]
        parts = sorted(
            w for w in words
            if x0 < (w[0] + w[2]) / 2 < x1 and y0 < (w[1] + w[3]) / 2 < y1
        )
        text = "".join(w[4] for w in parts)
        if text != cell["amount"]:
            raise ValueError(f"Label cross-check failed {cell} {text}")
    image = page.get_pixmap(dpi=144, colorspace=fitz.csRGB, alpha=False)
    return {
        "raster_size": [image.width, image.height],
        "rgb144_sha256": digest(image.samples),
        "contents_sha256": digest(page.read_contents()),
    }


def main(out):
    sources = load("manifest.json", MANIFEST)["sources"]
    truth = {doc["id"]: doc for doc in load("truth.json", TRUTH)}
    proof = {"pymupdf": fitz.VersionBind, "manifest_sha256": MANIFEST,
             "truth_sha256": TRUTH, "pages": []}
    for subdir in ("pdfs", "original"):
        (out / subdir).mkdir(parents=True, exist_ok=True)
    for s in sources:
        path = source(s, out / "pdfs")
        with fitz.open(path) as doc:
            if len(doc) != s["pages"]:
                raise ValueError(f"Changed page count {path}")
            if not s["label_page"]:
                continue
            d = truth.pop(s["id"])
            if (d["url"], d["source_sha256"], d["page"]) != (
                    s["url"], s["sha256"], s["label_page"]):
                raise ValueError(f"Wrong source for {path}")
            p = s["label_page"] - 1
            fingerprint = check_page(doc[p], d["targets"])
            with fitz.open() as one:
                one.insert_pdf(doc, from_page=p, to_page=p, links=False)
                raw = one.tobytes(garbage=1, no_new_id=True)
            with fitz.open(stream=raw, filetype="pdf") as check:
                if len(check) != 1 or check_page(check[0], d["targets"]) != fingerprint:
                    raise ValueError(f"Page export mismatch {path}")
            (out / "original" / path.name).write_bytes(raw)
            proof["pages"].append(dict(id=s["id"], page=p+1,
                                       original_sha256=digest(raw), **fingerprint))
    if truth:
        raise ValueError(f"Unused labels {list(truth)}")
    (out / "proof.json").write_text(json.dumps(proof, indent=2) + "\n")
    print(len(sources), "sources,", sum(s["pages"] for s in sources), "pages,",
          len(proof["pages"]), "single-page samples verified")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "."))
