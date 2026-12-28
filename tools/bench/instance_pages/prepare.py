"""Independently transcribe consecutive cash flow pages with account anchors."""

# Local replay runs Poppler and curl with fixed argv.
# ruff: noqa: S603, S607

import json
import re
import subprocess
import sys
from bisect import bisect_right
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from arb_locked.prepare import (
    amount,
    compact,
    fingerprint,
    poppler,
    render,
    require,
    sha,
)  # noqa: E402

MANIFEST = Path(__file__).with_name("inputs.json")


def bounds(group):
    return [round(op(w[i] for w in group), 2) for i, op in enumerate((min, min, max, max))]


def reference(page, spec, years, transcription):
    plain, positions, _, _ = transcription
    groups = []
    for w in sorted(page.get_text("words"), key=lambda w: w[1]):
        if not groups or w[1] - groups[-1][0][1] > 3.5:
            groups.append([])
        groups[-1].append(w)
    cuts = spec["cuts"]
    count = 0
    rows = []
    anchors = []
    i = j = 0
    while i < len(groups):
        length = spec["joins"].get(str(i), 1)
        words = [w for line in groups[i : i + length] for w in sorted(line)]
        i += length
        # A few PDFs contain an overprinted letter inside the full word.
        words = [
            w
            for w in words
            if not (
                w[0] < cuts[0]
                and len(w[4]) == 1
                and w[4].isalpha()
                and any(
                    len(v[4]) > 1
                    and w[4] in v[4]
                    and v[0] - 0.1 <= w[0]
                    and w[2] <= v[2] + 0.1
                    and abs(w[1] - v[1]) < 0.1
                    for v in words
                )
            )
        ]
        lanes = [[] for _ in range(len(cuts) + 1)]
        for w in words:
            lanes[bisect_right(cuts, (w[0] + w[2]) / 2)].append(w)
        values = ["".join(w[4] for w in lane) for lane in lanes[1:]]
        if [re.findall(r"(?<!\d)20\d\d(?!\d)", v) for v in values] == [[y] for y in years]:
            require(any(compact("".join(values)) in p for p in plain), "Year row mismatch")
            count += 1
            continue
        if not spec["y"][0] < words[0][1] < spec["y"][1] or not any(values):
            continue
        # A second printed date and unit repeat above the supplemental schedule.
        if not lanes[0] and compact("".join(values)) in {"December31,", "(inmillions)"}:
            continue
        label = " ".join(w[4] for w in lanes[0])
        require(any(c.isalpha() for c in label), f"Account absent at {i}")
        require(count or spec.get("carry"), "Missing printed periods")
        joined = compact("".join(w[4] for w in words))
        confirmed = next(
            (
                k + n
                for k in range(j, len(plain))
                for n in range(1, min(3, len(plain) - k) + 1)
                if "".join(plain[k : k + n]) == joined
            ),
            None,
        )
        require(confirmed is not None, f"Disputed row at {i}")
        j = confirmed
        core = [w for lane in lanes[1:] for w in lane if w[4] != "$"]
        ys = [(w[1] + w[3]) / 2 for w in core]
        fields = []
        boxes = []
        blank = []
        for c, (lane, v) in enumerate(zip(lanes[1:], values, strict=True), 1):
            pop = "".join(
                t
                for x, t in sorted(
                    (x, t)
                    for x, y, t in positions
                    if bisect_right(cuts, x) == c and min(ys) - 5 <= y <= max(ys) + 5
                )
            )
            require(
                compact(pop).removeprefix("$") == compact(v).removeprefix("$"),
                f"Lane {i} {c} {v} {pop}",
            )
            if not lane:
                blank.append(c - 1)
                fields.append(None)
                boxes.append([0] * 4)
            else:
                fields.append(amount(v))
                boxes.append(bounds([w for w in lane if w[4] != "$"]))
        rows.append(dict(label=label, values=fields, boxes=boxes, blank=blank))
        anchors.append(bounds(lanes[0]))
    require(rows and bool(count) != bool(spec.get("carry")), "Header policy differs")
    return rows, anchors


def build(root, sources):
    (root / "raw").mkdir(exist_ok=True, parents=True)
    (root / "pdfs").mkdir()
    truth = {}
    labels = {}
    for name, s in sources.items():
        src = root / "raw" / (name + ".pdf")
        if not src.is_file():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-filesize",
                    "7800000",
                    "--max-time",
                    "90",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Source changed")
        start = s["page"]
        parts = s["panels"]
        dest = root / "pdfs" / src.name
        with pdf.open(src) as doc, pdf.open() as sliced:
            sliced.insert_pdf(doc, from_page=start - 1, to_page=start + len(parts) - 2, links=False)
            sliced.save(dest, garbage=2, deflate=True, no_new_id=True)
        key = blake3(dest.read_bytes()).hexdigest()
        with pdf.open(src) as doc, pdf.open(dest) as sliced:
            require(len(sliced) == len(parts), "Missing page")
            for index, panel in enumerate(parts):
                page = start + index
                ref = f"{name}@{index + 1}"
                if panel.get("carry"):
                    require(
                        0 < index < len(parts) - 1
                        and not parts[index - 1].get("carry")
                        and not parts[index + 1].get("carry")
                        and panel["cuts"] == parts[index - 1]["cuts"],
                        "Unbounded continuation",
                    )
                raster = render(src, page)
                require(render(dest, index + 1) == raster, "Changed rendering " + ref)
                rows, anchors = reference(doc[page - 1], panel, s["years"], poppler(src, page))
                require(
                    (rows, anchors)
                    == reference(sliced[index], panel, s["years"], poppler(dest, index + 1)),
                    "Changed slice " + ref,
                )
                truth[ref] = dict(
                    years=s["years"], rows=rows, raster_sha256=raster, source_blake3=key
                )
                labels[ref] = anchors
    return truth, labels


if __name__ == "__main__":
    work = Path(sys.argv[1])
    manifest = json.loads(MANIFEST.read_bytes())
    truth, labels = build(work, manifest["sources"])
    for key, data in [("truth", truth), ("label_boxes", labels)]:
        require(fingerprint(data) == manifest[key], "Unexpected " + key + " digest")
        (work / (key + ".json")).write_text(json.dumps(data, sort_keys=True, indent=2) + "\n")
