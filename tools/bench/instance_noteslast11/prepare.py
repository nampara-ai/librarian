"""Freeze physical anchors for a cash statement and its immediately preceding page."""

# Source retrieval uses curl with the fixed published URLs and arguments.
# ruff: noqa: S603, S607
import json
import subprocess
import sys
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from arb_locked.prepare import norm  # noqa: E402
from instance_pages.prepare import (  # noqa: E402
    bounds,
    fingerprint,
    poppler,
    reference,
    render,
    require,
    sha,
)


def printed(page, spec, kind, stream):
    lines = []
    for word in sorted(page.get_text("words"), key=lambda w: w[1]):
        if not lines or word[1] - lines[-1][0][1] > 3.5:
            lines.append([])
        lines[-1].append(word)
    pop = norm("".join(stream[0]))

    def locate(text, full=True):
        target = norm(text)
        matches = []
        for line in lines:
            ordered = sorted(line)
            value = norm("".join(w[4] for w in ordered))
            if value == target if full else target in value:
                matches.append(ordered)
        if len(matches) > 1 and spec["scope"] == "parent":
            matches = [line for line in matches if "parent" in norm("".join(w[4] for w in line))]
            # Adjacent financial schedules can repeat the same parent label.
            # Attach the final occurrence, adjacent to the preceding income statement.
            matches = matches[-1:]
        require(len(matches) == 1 and target in pop, (kind, "source phrase", text))
        row = matches[0]
        if not full:
            # The company name can end with a possessive and appear inside a sentence.
            for start in range(len(row)):
                if norm("".join(w[4] for w in row[start:])).startswith(target):
                    for end in range(start + 1, len(row) + 1):
                        if target in norm("".join(w[4] for w in row[start:end])):
                            return bounds(row[start:end])
        return bounds(row)

    out = {}
    if kind == spec["entity_page"]:
        out["issuer"] = locate(spec["entity"], False)
        if spec["note"]:
            out["qualifier"] = locate(spec["note"])
    if kind == 2:
        out["statement"] = locate(spec["statement"])
        lines = [
            line
            for line in lines
            if out["statement"][1] + 3.5 < line[0][1] < spec["baselines"][0] - 4
        ]
        terms = [w for line in lines for w in line if norm(w[4]) == spec["unit"]]
        require(len(terms) == 1 and spec["unit"] in pop, "Unit")
        out["unit"] = bounds(terms)
        years = []
        for left, right, yr in zip(
            spec["cuts"],
            spec["cuts"][1:] + [page.rect.width],
            spec["years"],
            strict=True,
        ):
            [year] = [
                w for line in lines for w in line if left < (w[0] + w[2]) / 2 < right and w[4] == yr
            ]
            years.append(year)
        require(
            max(w[1] for w in years) - min(w[1] for w in years) < 3.5,
            "Nonlinear heading",
        )
        out["periods"] = [bounds([year]) for year in years]
    return out


def account(page, spec, stream):
    # Poppler measures from MediaBox. PyMuPDF clips to the intersecting CropBox.
    require(page.rotation == 0, "Unexpected rotation")
    dx = max(0, page.cropbox.x0 - page.mediabox.x0)
    dy = max(0, page.cropbox.y0)
    stream = (stream[0], [(x - dx, y - dy, t) for x, y, t in stream[1]], *stream[2:])
    rows = []
    labels = []
    for y in spec["baselines"]:
        controls = dict(y=[y - 4, y + 4], cuts=spec["cuts"], joins={})
        marks, rects = reference(page, controls, spec["years"], stream)
        require(
            len(marks) == 1 and all(v is not None for v in marks[0]["values"]),
            "Account incomplete",
        )
        rows += marks
        labels += rects
    require(
        norm(rows[0]["label"]) == "netincome"
        and norm(rows[1]["label"]).startswith("netcash")
        and norm(rows[1]["label"]).endswith("operatingactivities"),
        "Account label",
    )
    return rows, labels


def prepare(root, sources):
    (root / "raw").mkdir(exist_ok=True, parents=True)
    (root / "pdfs").mkdir()
    marks = {}
    for name, s in sources.items():
        src = root / "raw" / s["file"]
        if not src.exists():
            subprocess.run(
                [
                    "curl",
                    "-fsSL",
                    "--max-filesize",
                    "12000000",
                    "--max-time",
                    "90",
                    s["url"],
                    "-o",
                    src,
                ],
                check=True,
            )
        require(sha(src.read_bytes()) == s["sha256"], "Original changed")
        n = s["page"]
        path = root / "pdfs" / (name + ".pdf")
        with pdf.open(src) as original, pdf.open() as sliced:
            sliced.insert_pdf(original, from_page=n - 1, to_page=n, links=False)
            sliced.save(path, garbage=2, deflate=True, no_new_id=True)
        record = dict(source_blake3=blake3(path.read_bytes()).hexdigest(), anchors={}, rasters=[])
        with pdf.open(src) as original, pdf.open(path) as sliced:
            require(len(sliced) == 2, "Pair size")
            for pn in (1, 2):
                page = n + pn - 1
                raster = render(src, page)
                sliced_image = render(path, pn)
                rec = dict(original=raster, slice=sliced_image)
                if raster != sliced_image:
                    # A secondary complete rendering and extracted word stream must match.
                    # Compare the independently rendered upper page through the last
                    # marked amount including a full line-height margin.
                    require(pn == 2, "Changed first page")
                    p1, p2 = original[page - 1], sliced[pn - 1]
                    require(p1.get_text("words") == p2.get_text("words"), "Changed words")
                    for zoom in (1, 2):

                        def mu(p, zoom=zoom):
                            return sha(
                                p.get_pixmap(
                                    matrix=pdf.Matrix(zoom, zoom), colorspace=pdf.csGRAY
                                ).samples
                            )

                        rec["mu" + str(zoom)] = mu(p1)
                        require(rec["mu" + str(zoom)] == mu(p2), "Changed rendering")

                    def pp(p, z):
                        raw = subprocess.check_output(
                            [
                                "pdftoppm",
                                "-q",
                                "-f",
                                str(z),
                                "-l",
                                str(z),
                                "-singlefile",
                                "-r",
                                "72",
                                "-gray",
                                p,
                            ]
                        )
                        return raw.split(b"\n", 3)

                    h1, d1, m1, x = pp(src, page)
                    h2, d2, m2, y = pp(path, pn)
                    width = int(d1.split()[0])
                    require(
                        h1 == h2 and d1 == d2 and m1 == m2 and len(x) == len(y),
                        "Changed raster shape",
                    )
                    different = [
                        i // width for i, (u, v) in enumerate(zip(x, y, strict=True)) if u != v
                    ]
                    require(min(different) > max(s["baselines"]) + 20, "Changed marked rendering")
                    rec.update(
                        first_row=min(different),
                        last_row=max(different),
                        changed_pixels=len(different),
                    )
                record["rasters"].append(rec)
                a, b = poppler(src, page), poppler(path, pn)
                words = printed(original[page - 1], s, pn, a)
                require(words == printed(sliced[pn - 1], s, pn, b), "Changed anchor")
                record["anchors"][str(pn)] = words
                if pn == 2:
                    values = account(original[page - 1], s, a)
                    require(values == account(sliced[pn - 1], s, b), "Changed row")
                    record["rows"], record["label_boxes"] = values
        marks[name] = record
    return marks


if __name__ == "__main__":
    root = Path(sys.argv[1])
    lock = json.loads((HERE / "inputs.json").read_bytes())
    marks = prepare(root, lock["sources"])
    require(fingerprint(marks) == lock["truth"], "Changed evidence")
    (root / "truth.json").write_text(json.dumps(marks, sort_keys=True, indent=2) + "\n")
