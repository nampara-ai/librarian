"""Materialize signed quantity transfer cases in two formats without any parser access."""

import argparse
import csv
import hashlib
import html
import json
import re
from pathlib import Path

SOURCES = {
    "airports": (
        "vega/vega-datasets",
        "data/airports.csv",
        "114c202bcc6784c8358b54f9ef152c54ec6c5fba",
        "caeb10d97cf2946792f7f2b4e28b692c655bb6c5f0a8e048ea3625b538266dd3",
        32,
        ("latitude", "longitude"),
    ),
    "mtcars": (
        "vincentarelbundock/Rdatasets",
        "csv/datasets/mtcars.csv",
        "6bb1f908c4b680e73c86111d8cca0b6e2d3769ec",
        "4d6dfa9b029dbcc15333a6e3598803fae8ae7c4d08605040b1706e6367695058",
        32,
        ("mpg", "cyl", "disp", "hp", "drat", "wt", "qsec", "gear", "carb"),
    ),
    "swiss": (
        "vincentarelbundock/Rdatasets",
        "csv/datasets/swiss.csv",
        "625191d50480a61e14ac509d04e2d967d98bd87d",
        "e9ee520d190a6586bb3072d5b4cace46930ce3eb3c85ba6d70fc2afa1e37dae8",
        47,
        ("Fertility", "Agriculture", "Examination", "Education", "Catholic", "Infant.Mortality"),
    ),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def dump(obj):
    return (json.dumps(obj, sort_keys=True, separators=(",", ":")) + "\n").encode("ascii")


def html_page(grid):
    content = ['<!doctype html><html><head><meta charset="utf-8"></head><body><table>']
    for i, row in enumerate(grid):
        tag = "th" if i == 0 else "td"
        content.append("<tr>" + "".join(f"<{tag}>{html.escape(s)}</{tag}>" for s in row) + "</tr>")
    content.append("</table></body></html>")
    return ("\n".join(content) + "\n").encode("ascii")


def pdf_page(grid):
    # A standard Type 1 Courier glyph at 10pt is 6pt wide. All inputs are ASCII.
    edges = [30]
    for column in zip(*grid, strict=True):
        edges.append(edges[-1] + 6 * max(map(len, column)) + 16)
    width = edges[-1] + 30
    height = 60 + 16 * len(grid)
    top = height - 30
    drawing = ["0 G 0.5 w"]
    for x in edges:
        drawing.append(f"{x} 30 m {x} {top} l S")
    for r in range(len(grid) + 1):
        y = top - r * 16
        drawing.append(f"30 {y} m {edges[-1]} {y} l S")
    for r, row in enumerate(grid):
        face = "B" if r == 0 else "R"
        for c, s in enumerate(row):
            numeric = r and re.fullmatch(r"-?[0-9]+(?:\.[0-9]+)?", s)
            x = edges[c + 1] - 8 - 6 * len(s) if numeric else edges[c] + 8
            text = re.sub(r"([\\()])", r"\\\1", s)
            drawing.append(f"BT /{face} 10 Tf {x} {top - 12 - r * 16} Td ({text}) Tj ET")
    stream = "\n".join(drawing) + "\n"
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] "
        "/Resources << /Font << /R 4 0 R /B 5 0 R >> >> /Contents 6 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold /Encoding /WinAnsiEncoding >>",
        f"<< /Length {len(stream)} >>\nstream\n{stream}endstream",
    ]
    result = "%PDF-1.4\n"
    offsets = ["0000000000 65535 f \n"]
    for i, object_text in enumerate(objects, 1):
        offsets.append(f"{len(result):010} 00000 n \n")
        result += f"{i} 0 obj\n{object_text}\nendobj\n"
    start = len(result)
    result += f"xref\n0 {len(offsets)}\n" + "".join(offsets)
    result += f"trailer\n<< /Size {len(offsets)} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    return result.encode("ascii")


def data(source):
    for name, (_, _, _, expected, count, quantities) in SOURCES.items():
        path = source / (name + ".csv")
        content = path.read_bytes()
        assert digest(content) == expected
        grid = list(csv.reader(content.decode("utf-8").splitlines()))[: count + 1]
        assert len(grid) == count + 1
        assert len(set(row[0] for row in grid)) == len(grid)
        yield name, grid, [grid[0].index(h) for h in quantities]
    # A route register. Every digit-bearing field is metadata or visibly malformed.
    grid = [["Stop", "Permit ID", "Assigned year", "Route code", "Inspection"]]
    for i in range(12):
        bad = ("3..6 km", "4.2 m?", "pending", "91x", "--", "see file")[i % 6]
        grid.append([f"Gate {chr(65 + i)}", str(34016720 + i), str(2010 + i), f"R-{23 + i}", bad])
    yield "register", grid, []


def build(source, root):
    docs = []
    inputs = root / "inputs"
    inputs.mkdir(parents=True)
    for name, grid, columns in data(source):
        assert all(len(row) == len(grid[0]) for row in grid)
        for row in grid[1:]:
            assert all(re.fullmatch(r"-?[0-9]+(?:\.[0-9]+)?", row[c]) for c in columns)
        for fmt, render in (("html", html_page), ("pdf", pdf_page)):
            key = f"{name}_{fmt}"
            blob = render(grid)
            (inputs / f"{key}.{fmt}").write_bytes(blob)
            docs.append(
                {
                    "id": key,
                    "domain": name,
                    "format": fmt,
                    "grid": grid,
                    "quantity_columns": columns,
                    "sha256": digest(blob),
                }
            )
    raw = dump(sorted(docs, key=lambda d: d["id"]))
    (root / "truth.json").write_bytes(raw)
    print(digest(raw))


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("source", type=Path)
    a.add_argument("destination", type=Path)
    p = a.parse_args()
    build(p.source, p.destination)
