"""Reproduce the private 2024 cash flow references from issuer PDFs."""

import argparse
import json
import subprocess
import sys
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
    rows,
    sha,
)

__all__ = ["amount", "norm", "fingerprint", "sha", "require", "MANIFEST"]
MANIFEST = Path(__file__).with_name("inputs.json")


def join_lines(page, plain, items, wraps):
    """Verify hand-recorded line joins with both PDF transcriptions."""
    words = sorted(page.get_text("words"), key=lambda w: w[1])
    lines = []
    for w in words:
        if not lines or w[1] > lines[-1][0][1] + 2.5:
            lines.append([])
        lines[-1].append(w)
    mu = [" ".join(w[4] for w in sorted(row)) for row in lines]
    pop = [v.strip() for v in plain.splitlines() if v.strip()]
    for row, before, prior in wraps:
        prefix = mu[before]
        require(compact(prefix) == compact(pop[prior]), "Prefix disagrees")
        require(compact(mu[before + 1]) == compact(pop[prior + 1]), "Wrapped row disagrees")
        require(compact(mu[before + 1]).startswith(compact(items[row]["label"])), "Wrong account")
        items[row]["label"] = prefix + " " + items[row]["label"]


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
            raster = sha(page.get_pixmap().samples)
            report.select([idx - 1])
            report.save(destination, garbage=1, deflate=True, no_new_id=True)
        with pdf.open(destination) as one:
            require(len(one) == 1 and sha(one[0].get_pixmap().samples) == raster, "Changed page")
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
