"""Reproduce the private 2025 cash flow references from issuer PDFs."""

import argparse
import json
import re
import subprocess
import sys
from bisect import bisect_right
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_issuers.prepare import (  # noqa: E402
    amount,
    compact,
    fingerprint,
    norm,
    require,
    sha,
)

__all__ = ["amount", "norm", "fingerprint", "sha", "require", "MANIFEST"]
MANIFEST = Path(__file__).with_name("inputs.json")


def printed(s):
    """Resolve an accessibility spelling only on complete debit tokens."""
    return re.sub(r"^negative([0-9][0-9,]*(?:\.[0-9]+)?\))$", r"(\1", s)


def rows(page, spec, plain):
    # Define column boundaries from the source alone. Each included amount
    # must occur on the same printed baseline as its account and agree in
    # signed order in Poppler's independent plain-text transcription.
    mu = sorted(page.get_text("words"), key=lambda w: (w[1], w[0]))
    lines = []
    for w in mu:
        if not lines or w[1] > lines[-1][0][1] + 3.5:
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
        cells = [printed("".join(w[4] for w in f)) for f in fields[1:]]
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
        for start in range(k, len(cleaned)):
            if cleaned[start] == whole:
                k = start + 1
                break
            if start + 1 < len(cleaned) and cleaned[start] + cleaned[start + 1] == whole:
                k = start + 2
                break
        else:
            raise ValueError(f"Printed line disagreement at {y}")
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


def join_lines(page, plain, items, wraps):
    """Verify hand-recorded line joins with both PDF transcriptions."""
    words = sorted(page.get_text("words"), key=lambda w: w[1])
    lines = []
    for w in words:
        if not lines or w[1] > lines[-1][0][1] + 3.5:
            lines.append([])
        lines[-1].append(w)
    mu = [" ".join(w[4] for w in sorted(row)) for row in lines]
    pop = [v.strip() for v in plain.splitlines() if v.strip()]
    for row, before, prior in wraps:
        prefix = mu[before]
        require(compact(prefix) == compact(pop[prior]), "Prefix disagrees")
        following = compact(mu[before + 1])
        require(
            any(following == compact("".join(pop[prior + 1 : prior + 1 + j])) for j in (1, 2)),
            "Wrapped row disagrees",
        )
        require(compact(mu[before + 1]).startswith(compact(items[row]["label"])), "Wrong account")
        items[row]["label"] = prefix + " " + items[row]["label"]


def render(path, idx):
    page = str(idx)
    pixels = subprocess.check_output(
        ["pdftoppm", "-q", "-f", page, "-l", page, "-singlefile", "-r", "72", "-gray", path]
    )
    require(pixels.startswith(b"P5") and len(pixels) > 250000, "Invalid grayscale page")
    return sha(pixels)


def build(root, spec):
    (root / "raw").mkdir(parents=True, exist_ok=True)
    (root / "pdfs").mkdir()
    truth = {}
    for stem, s in spec["sources"].items():
        src = root / "raw" / s["file"]
        if not src.exists():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-time",
                    "90",
                    "--max-filesize",
                    "12000000",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Wrong source")
        idx = s["page"]
        plain = subprocess.check_output(
            ["pdftotext", "-layout", "-q", "-f", str(idx), "-l", str(idx), src, "-"], text=True
        )
        destination = root / "pdfs" / (stem + ".pdf")
        with pdf.open(src) as report:
            page = report[idx - 1]
            items = rows(page, s, plain)
            join_lines(page, plain, items, s["wraps"])
            raster = render(src, idx)
            with pdf.open() as single:
                single.insert_pdf(report, from_page=idx - 1, to_page=idx - 1, links=False)
                single.save(destination, garbage=2, deflate=True, no_new_id=True)
        with pdf.open(destination) as one:
            require(len(one) == 1 and render(destination, 1) == raster, "Changed grayscale page")
            again = rows(one[0], s, plain)
            join_lines(one[0], plain, again, s["wraps"])
            require(again == items, "Changed transcription")
        truth[stem] = dict(
            rows=items,
            years=s["years"],
            source_blake3=blake3(destination.read_bytes()).hexdigest(),
            raster_sha256=raster,
        )
    return truth


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("root", type=Path)
    root = cli.parse_args().root
    spec = json.loads(MANIFEST.read_bytes())
    truth = build(root, spec)
    require(fingerprint(truth) == spec["lock"], "Changed answer")
    (root / "truth.json").write_text(json.dumps(truth, indent=2, sort_keys=True) + "\n")


if __name__ == "__main__":
    main()
