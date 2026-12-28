"""Bind the physical instance reference builder to the leader study manifest."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from arb_locked.prepare import poppler, reference  # noqa: E402
from instance_fresh.prepare import (  # noqa: E402
    amount,
    build,
    fingerprint,
    locate,
    norm,
    printed,
    require,
    save,
    sha,
)

MANIFEST = Path(__file__).with_name("inputs.json")
__all__ = ["amount", "norm", "printed", "require", "sha", "fingerprint", "MANIFEST"]


def paired(work, sources):
    key = build(work, sources)
    for name, spec in sources.items():
        if "supplement" not in spec:
            continue
        extra = dict(spec, y=spec["supplement"])
        require(extra["y"][0] > spec["y"][1], "Overlapping statement bands")
        raw = work / "raw" / spec["file"]
        selected = work / "pdfs" / (name + ".pdf")
        n = spec["page"]
        with pdf.open(raw) as source, pdf.open(selected) as one:
            rows = reference(source[n - 1], extra, *poppler(raw, n))
            require(reference(one[0], extra, *poppler(selected, 1)) == rows, "Supplement changed")
        key[name]["rows"].extend(rows)
    return key


if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth = paired(work, manifest["sources"])
    require(fingerprint(truth) == manifest["lock"], "Wrong answer digest")
    labels = locate(work, manifest["sources"], truth)
    require(fingerprint(labels) == manifest["label_lock"], "Wrong label digest")
    save(work, truth, labels)
