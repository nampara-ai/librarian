"""Prepare private cash-flow reference ledgers using two source readers."""

import argparse
import hashlib
import json
import re
import subprocess
import unicodedata
from bisect import bisect_right
from decimal import Decimal
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

MANIFEST = Path(__file__).with_name("inputs.json")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(b):
    return hashlib.sha256(b).hexdigest()


def fingerprint(value):
    return sha(json.dumps(value, sort_keys=True, ensure_ascii=False).encode())


def norm(s):
    return re.sub(r"[^a-z0-9]", "", unicodedata.normalize("NFKC", s).casefold())


def amount(s):
    s = s.strip().removeprefix("$")
    if s in ("—", "–", "-"):
        return None
    require(
        re.fullmatch(r"(\()?(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:\.[0-9]+)?(?(1)\))", s),
        f"Check amount {s}",
    )
    return str(Decimal(s.replace(",", "").replace("(", "-").replace(")", "")))


def compact(s):
    return re.sub(r"\s+", "", unicodedata.normalize("NFKC", s)).replace("−", "-")


def rows(page, spec, plain):
    # Define column boundaries from the source alone. Each included amount
    # must occur on the same printed baseline as its account and agree in
    # signed order in Poppler's independent plain-text transcription.
    mu = sorted(page.get_text("words"), key=lambda w: (w[1], w[0]))
    lines = []
    for w in mu:
        if not lines or w[1] > lines[-1][0][1] + 2.5:
            lines.append([])
        lines[-1].append(w)
    years = spec["years"]
    cuts = spec["cuts"]
    require(len(cuts) == len(years) == 3, "Expected three comparative years")
    cleaned = [compact(t) for t in plain.splitlines() if compact(t)]
    k = 0
    out = []
    header = False
    for line in lines:
        line.sort(key=lambda w: w[0])
        y = sum(w[1] for w in line) / len(line)
        fields = [[] for _ in range(4)]
        for w in line:
            j = bisect_right(cuts, (w[0] + w[2]) / 2)
            fields[j].append(w)
        cells = ["".join(w[4] for w in f) for f in fields[1:]]
        if cells == years:
            header = True
            continue
        if not (spec["y"][0] < y < spec["y"][1]):
            continue
        if not any(re.search(r"\d", s) for s in cells):
            continue
        acc = " ".join(w[4] for w in fields[0])
        require(header and any(c.isalpha() for c in acc), f"Bad label {y}, {acc}")
        whole = compact(acc + "".join(cells))
        require(whole in cleaned[k:], f"Independent disagreement {y} {whole}")
        k = cleaned.index(whole, k) + 1
        values = list(map(amount, cells))
        boxes = []
        for f in fields[1:]:
            noncash = [w for w in f if w[4] != "$"]
            boxes.append(
                [
                    round(v, 2)
                    for v in (
                        min(w[0] for w in noncash),
                        min(w[1] for w in noncash),
                        max(w[2] for w in noncash),
                        max(w[3] for w in noncash),
                    )
                ]
            )
        out.append(dict(label=acc, values=values, boxes=boxes))
    require(out and header, "No printed numbers")
    return out


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    root = cli.parse_args().root
    (root / "raw").mkdir(parents=True, exist_ok=True)
    (root / "pdfs").mkdir()
    spec = json.loads(MANIFEST.read_bytes())
    data = {}
    for stem, s in spec["sources"].items():
        src = root / "raw" / s["file"]
        if not src.is_file():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "25000000",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Changed annual report")
        page = s["page"]
        plain = subprocess.check_output(
            ["pdftotext", "-layout", "-q", "-f", str(page), "-l", str(page), src, "-"], text=True
        )
        target = root / "pdfs" / (stem + ".pdf")
        with pdf.open(src) as original:
            p = original[page - 1]
            items = rows(p, s, plain)
            raster = sha(p.get_pixmap().samples)
            original.select([page - 1])
            original.save(target, garbage=1, deflate=True, no_new_id=True)
        with pdf.open(target) as one:
            require(len(one) == 1 and sha(one[0].get_pixmap().samples) == raster, "Page changed")
        data[stem] = dict(
            source_blake3=blake3(target.read_bytes()).hexdigest(),
            raster_sha256=raster,
            years=s["years"],
            rows=items,
        )
    require(fingerprint(data) == spec["lock"], "Changed reference")
    (root / "truth.json").write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
