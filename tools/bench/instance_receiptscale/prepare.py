"""Reconstruct one physical net income row and independent caption boxes per issuer."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from instance_receipts10.prepare import assemble, fingerprint, require  # noqa: E402


def anchors(path, s):
    with pdf.open(path) as doc:
        words = doc[0].get_text("words", sort=True)

    def line(label):
        first = next(w for w in words if w[4].casefold() == label.split()[0].casefold())
        hits = [w for w in words if abs(w[1] - first[1]) < 2]
        require(" ".join(w[4] for w in hits).casefold() == label.casefold(), "Line mismatch")
        return [round(f(w[i] for w in hits), 3) for i, f in enumerate([min, min, max, max])]

    title = line(s["entity"])
    years = line(" ".join(s["years"]))
    scale = line("(In " + s["unit"] + ")")
    require(title[1] < years[1] < scale[1] < s["y"][0], "Geometry")
    return dict(title=title, years=years, scale=scale)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    spec = json.loads((HERE / "inputs.json").read_text())
    data = assemble(root, spec["sources"])
    for k, v in data.items():
        require(fingerprint(v) == spec[k], "Changed reference")
        (root / (k + ".json")).write_text(json.dumps(v, sort_keys=True) + "\n")
    for k, s in spec["sources"].items():
        require(s["anchors"] == anchors(root / "pdfs" / (k + ".pdf"), s), "Physical headings")
