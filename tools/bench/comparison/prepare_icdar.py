"""Download and normalize native table PDFs and annotations. Requires pymupdf 1.26.6 and defusedxml.
Run in a scratch folder. Store outputs and downloaded data outside the source repo.
The two practice sets are training. The competition set is separate evaluation.
"""

import argparse
import collections
import hashlib
import json
import subprocess
import unicodedata
import zipfile
from pathlib import Path

import pymupdf as fitz
from defusedxml import ElementTree as ET

URL = "https://tamirhassan.com/html/files/"
FILES = {
    "eu-dataset-20130324.zip": "8b5ce7e68fc1bccef88141fb148f160e26f1aba46712e953c9f6a53b7360cbaa",
    "us-gov-dataset-20130324.zip": "66a62f80acd59bcefb32df9f751516ae4edae7bfc23a1dd782055ec2015556bd",
    "icdar2013-competition-dataset-with-gt.zip": "3c005732f5f829a0c1f5c50bf92cd13cbe935e5ad717a0631ca8d7a04b0e01e9",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def text_id(pg):
    s = "".join(c for c in unicodedata.normalize("NFKC", pg.get_text()).casefold() if c.isalnum())
    return sha(s.encode()) if len(s) >= 40 else None


def bbox(box, height):
    lo, hi = sorted(float(box.attrib[k]) for k in ("x1", "x2"))
    bottom, top = sorted(float(box.attrib[k]) for k in ("y1", "y2"))
    return dict(x=lo, y=height - top, w=hi - lo, h=top - bottom)


def parse_region(region, extent, pg, table_id):
    cells = []
    warnings = set()
    occupied = set()
    if extent is None:
        warnings.add("missing_region")

    def read_box(elem):
        try:
            return bbox(elem.find("bounding-box"), pg.rect.height)
        except (ValueError, AttributeError, KeyError):
            warnings.add("malformed_box")
            return dict(x=0.0, y=0.0, w=0.0, h=0.0)

    for c in region.findall("cell"):
        b = read_box(c)
        if (
            min(b["x"], b["y"]) < -1
            or b["x"] + b["w"] > pg.rect.width + 1
            or b["y"] + b["h"] > pg.rect.height + 1
        ):
            warnings.add("out_of_bounds")
        row, col = (int(c.get("start-" + a)) for a in ("row", "col"))
        rs, cs = (
            int(c.get("end-" + a, c.get("start-" + a))) - int(c.get("start-" + a)) + 1
            for a in ("row", "col")
        )
        if min(row, col) < 0 or min(rs, cs) < 1:
            warnings.add("invalid_span")
        rs, cs = max(rs, 1), max(cs, 1)
        box = {(r, k) for r in range(row, row + rs) for k in range(col, col + cs)}
        if occupied & box:
            warnings.add("overlap")
        occupied.update(box)
        cells.append(
            dict(
                row=row,
                col=col,
                rowspan=rs,
                colspan=cs,
                bbox=b,
                text=" ".join(c.findtext("content", "").split()),
            )
        )
    if not cells:
        raise ValueError("empty region")
    minrow, mincol = (min(c[a] for c in cells) for a in ("row", "col"))
    for c in cells:
        c["row"] -= minrow
        c["col"] -= mincol
    rows, cols = (max(c[a] + c[a + "span"] for c in cells) for a in ("row", "col"))
    if extent is not None:
        area = read_box(extent)
    else:
        boxes = [c["bbox"] for c in cells]
        x, y = min(b["x"] for b in boxes), min(b["y"] for b in boxes)
        area = dict(
            x=x,
            y=y,
            w=max(b["x"] + b["w"] for b in boxes) - x,
            h=max(b["y"] + b["h"] for b in boxes) - y,
        )
    if (
        min(area["x"], area["y"]) < -1
        or area["x"] + area["w"] > pg.rect.width + 1
        or area["y"] + area["h"] > pg.rect.height + 1
    ):
        warnings.add("out_of_bounds")
    return dict(
        table_id=table_id,
        region_id=region.get("id"),
        bbox=area,
        rows=rows,
        cols=cols,
        row_offset=minrow,
        col_offset=mincol,
        row_increment=int(region.get("row-increment", 0)),
        col_increment=int(region.get("col-increment", 0)),
        usable=not warnings,
        warnings=sorted(warnings),
        cells=cells,
    )


def prepare(out, archives, split):
    base = out / split
    for p in ["pdfs", "pages", "labels"]:
        (base / p).mkdir(parents=True, exist_ok=False)
    manifest = []
    counts = collections.Counter()
    with (base / "labels.jsonl").open("x") as full:
        for archive in archives:
            with zipfile.ZipFile(archive) as z:
                for name in sorted(
                    n for n in z.namelist() if n.endswith(".pdf") and not n.startswith("__")
                ):
                    stem = name[:-4]
                    source = split + "-" + Path(stem).name
                    data = z.read(name)
                    (base / "pdfs" / (source + ".pdf")).write_bytes(data)
                    doc = fitz.open(stream=data, filetype="pdf")
                    structure = ET.fromstring(z.read(stem + "-str.xml"))
                    bounds = ET.fromstring(z.read(stem + "-reg.xml"))
                    manifest.append(
                        dict(
                            id=source,
                            archive=archive.name,
                            path=name,
                            xml_name=structure.get("filename"),
                            sha256=sha(data),
                            pages=len(doc),
                            page_text_hashes=[text_id(pg) for pg in doc],
                        )
                    )
                    counts.update(documents=1, pages=len(doc), tables=len(structure))
                    grouped = collections.defaultdict(list)
                    if len(structure) != len(bounds):
                        raise ValueError("annotation count mismatch")
                    for table, regions in zip(structure, bounds, strict=True):
                        for region in table.findall("region"):
                            page = int(region.attrib["page"])
                            extent = next(
                                (
                                    b
                                    for b in regions
                                    if b.get("page") == region.get("page")
                                    and b.get("id") == region.get("id")
                                ),
                                None,
                            )
                            t = parse_region(region, extent, doc[page - 1], table.get("id"))
                            grouped[page].append(t)
                            counts.update(
                                regions=1, cells=len(t["cells"]), usable_regions=int(t["usable"])
                            )
                            counts.update(t["warnings"])
                    for page, tables in sorted(grouped.items()):
                        pg = doc[page - 1]
                        key = f"{source}-p{page:03}"
                        one = fitz.open()
                        one.insert_pdf(doc, from_page=page - 1, to_page=page - 1)
                        file = base / "pages" / (key + ".pdf")
                        one.save(file, garbage=2, deflate=True, no_new_id=True)
                        one.close()
                        record = dict(
                            id=key,
                            source_id=source,
                            source_page=page,
                            pdf="pages/" + file.name,
                            width=pg.rect.width,
                            height=pg.rect.height,
                            rotation=pg.rotation,
                            sha256=sha(file.read_bytes()),
                            usable=all(t["usable"] for t in tables),
                            tables=tables,
                        )
                        row = json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n"
                        (base / "labels" / (key + ".json")).write_text(row)
                        full.write(row)
                        counts.update(labelled_pages=1, usable_pages=int(record["usable"]))
                    doc.close()
    (base / "manifest.json").write_text(json.dumps(manifest, indent=1))
    return dict(counts)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", type=Path, default=Path("."))
    ap.add_argument("--cache", type=Path, default=Path("."))
    args = ap.parse_args()
    args.cache.mkdir(exist_ok=True, parents=True)
    fitz.TOOLS.mupdf_display_errors(False)
    archives = []
    for name, expected in FILES.items():
        path = args.cache / name
        if not path.exists():
            subprocess.run(
                ["curl", "--fail", "--location", URL + name, "--output", path], check=True
            )
        if sha(path.read_bytes()) != expected:
            raise ValueError("unexpected download hash")
        archives.append(path)
    summary = dict(
        train=prepare(args.out, archives[:2], "train"),
        evaluation=prepare(args.out, archives[2:], "evaluation"),
    )
    summary["upstream"] = {URL + k: v for k, v in FILES.items()}
    summary["pymupdf"] = fitz.__version__
    (args.out / "counts.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(summary)


if __name__ == "__main__":
    main()
