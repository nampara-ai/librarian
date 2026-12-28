"""Pair native annual statements with exact row labels and physical anchors."""

import json
import sys
from pathlib import Path

import pymupdf as pdf

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from arb_locked.prepare import amount, build, fingerprint, norm, printed, require, sha  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")
__all__ = ["amount", "norm", "printed", "require", "sha", "fingerprint", "MANIFEST"]


def anchors(page, spec, rows):
    """Locate label words directly on the printed lines of the numeric row."""
    lines = []
    for w in sorted(page.get_text("words"), key=lambda w: w[1]):
        if not lines or w[1] - lines[-1][0][1] > 3.5:
            lines.append([])
        lines[-1].append(w)
    groups = []
    i = 0
    while i < len(lines):
        count = spec["joins"].get(str(i), 1)
        group = [w for line in lines[i : i + count] for w in sorted(line)]
        i += count
        groups.append(group)
    out = []
    used = set()
    for ref in rows:
        boxes = [b for b in ref["boxes"] if b[2] > b[0]]
        hits = [
            k
            for k, group in enumerate(groups)
            if any(
                a <= (w[0] + w[2]) / 2 <= c and b <= (w[1] + w[3]) / 2 <= d
                for a, b, c, d in boxes
                for w in group
            )
        ]
        require(len(hits) == 1 and hits[0] not in used, "Printed row is ambiguous")
        k = hits[0]
        used.add(k)
        group = groups[k]
        label = [w for w in group if (w[0] + w[2]) / 2 < spec["cuts"][0]]
        require(" ".join(w[4] for w in label) == ref["label"], "Printed caption mismatch")
        box = [round(func(w[i] for w in label), 2) for i, func in enumerate([min, min, max, max])]
        require(not out or box[1] > out[-1][1], "Label order")
        out.append(box)
    return out


def locate(root, sources, truth):
    boxes = {}
    for name, spec in sources.items():
        with (
            pdf.open(root / "pdfs" / (name + ".pdf")) as selected,
            pdf.open(root / "raw" / spec["file"]) as publisher,
        ):
            boxes[name] = anchors(selected[0], spec, truth[name]["rows"])
            require(
                boxes[name] == anchors(publisher[spec["page"] - 1], spec, truth[name]["rows"]),
                "Label geometry drift",
            )
    return boxes


def save(root, key, boxes):
    for name, content in (("truth", key), ("label_boxes", boxes)):
        (root / (name + ".json")).write_text(json.dumps(content, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth = build(work, manifest["sources"])
    require(fingerprint(truth) == manifest["lock"], "Wrong answer digest")
    labels = locate(work, manifest["sources"], truth)
    require(fingerprint(labels) == manifest["label_lock"], "Wrong label digest")
    save(work, truth, labels)
