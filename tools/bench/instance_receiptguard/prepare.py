"""Rebuild first-account references and independent issuer, title, year and scale boxes."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from instance_receipts10.prepare import assemble, fingerprint, require  # noqa: E402


def anchors(path, s):
    with pdf.open(path) as doc:
        words = [w for w in doc[0].get_text("words", sort=True) if w[1] < s["y"][0]]

    def span(label):
        n = len(label.split())
        parts = [words[i : i + n] for i in range(len(words))]
        [hits] = [
            line
            for line in parts
            if " ".join(w[4] for w in line).casefold() == label.casefold()
            and all(abs(w[1] - line[0][1]) < 2 for w in line)
        ]
        return [round(f(w[i] for w in hits), 3) for i, f in enumerate([min, min, max, max])]

    title = span(s["entity"])
    schedule = span("Consolidated statements of cash flows")
    years = span(" ".join(s["years"]))
    scale = span(s["caption"])
    require(title[1] < schedule[1] < min(years[1], scale[1]), "Titles")
    if s["line"] == "below":
        require(scale[1] > years[1] + 3.5, "Separate line")
    else:
        require(abs(scale[1] - years[1]) < 2 and scale[2] < years[0], "Inline caption")
    return dict(title=title, schedule=schedule, years=years, scale=scale)


if __name__ == "__main__":
    root = Path(sys.argv[1])
    spec = json.loads((HERE / "inputs.json").read_text())
    data = assemble(root, spec["sources"])
    for k, v in data.items():
        require(fingerprint(v) == spec[k], "Changed reference")
        (root / (k + ".json")).write_text(json.dumps(v, sort_keys=True) + "\n")
    for k, s in spec["sources"].items():
        require(s["anchors"] == anchors(root / "pdfs" / (k + ".pdf"), s), "Physical headings")
