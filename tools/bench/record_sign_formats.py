"""Replay the sign DEVELOPMENT patterns in four additional document formats.

Python 3.12.16, python-docx 1.2.0, python-pptx 1.0.2, openpyxl 3.1.5,
ReportLab 4.4.10, zlib 1.4, blake3 1.0.12. Same labels across formats.
The core PDF font uses an ASCII minus. Parse in a fresh private directory.
"""

import argparse
import json
import re
import subprocess
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile, ZipInfo

import docx
import openpyxl
import pptx
from blake3 import blake3
from record_signs import LOCK, compare, digest, render
from reportlab.lib.pagesizes import letter
from reportlab.pdfgen import canvas


def archive(app):
    # Fix office creation dates and ZIP metadata to make the inputs reproducible.
    buf, output = BytesIO(), BytesIO()
    app.save(buf)
    with ZipFile(buf) as source, ZipFile(output, "w") as dest:
        for name in sorted(source.namelist()):
            content = source.read(name)
            if name == "docProps/core.xml":
                content = re.sub(
                    rb"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ", b"2025-01-01T00:00:00Z", content
                )
            dest.writestr(ZipInfo(name), content)
    return output.getvalue()


def document(ext, grid, merge):
    if ext == "pdf":
        buf = BytesIO()
        t = canvas.Canvas(buf, pagesize=letter, invariant=1)
        top, xs = 707, (68, 218, 255, 395, 524)
        for x in xs:
            t.line(x, top - 26 * len(grid), x, top - (26 if merge and x == xs[2] else 0))
        for i, row in enumerate(grid):
            t.line(xs[0], top - 26 * i, xs[-1], top - 26 * i)
            t.setFont("Helvetica" if i else "Helvetica-Bold", 11)
            for x, text in zip(xs[:-1], row, strict=True):
                t.drawString(x + 4, top - 26 * i - 18, text)
        t.line(xs[0], top - 26 * len(grid), xs[-1], top - 26 * len(grid))
        t.save()
        return buf.getvalue()
    if ext == "xlsx":
        app = openpyxl.Workbook()
        sheet = app.active
        for row in grid:
            sheet.append(row)
        for cell in sheet[1]:
            cell.font = openpyxl.styles.Font(bold=True)
        if merge:
            sheet.merge_cells("B1:C1")
        return archive(app)
    if ext == "docx":
        app = docx.Document()
        cells = app.add_table(rows=len(grid), cols=4)
    else:
        app = pptx.Presentation()
        slide = app.slides.add_slide(app.slide_layouts[6])
        inch = pptx.util.Inches
        cells = slide.shapes.add_table(
            len(grid), 4, inch(0.25), inch(0.25), inch(9), inch(6.6)
        ).table
    for i, row in enumerate(grid):
        for j, text in enumerate(row):
            cell = cells.cell(i, j)
            cell.text = text
            if i == 0 and text:
                if ext == "pptx":
                    cell.text_frame.paragraphs[0].runs[0].font.bold = True
                else:
                    cell.paragraphs[0].runs[0].bold = True
    if merge:
        cells.cell(0, 1).merge(cells.cell(0, 2))
    return archive(app)


def sources():
    out = {}
    for ext in ("pdf", "docx", "pptx", "xlsx"):
        cases = list(render("dev"))
        if digest(cases) != LOCK["dev"]:
            raise ValueError("Changed development signs")
        for name, _, keys in cases:
            merge = name == "same"
            heading = [
                "Office",
                "2025" if merge else ("2018" if name == "separate" else ""),
                "" if merge else "2025",
                "2022",
            ]
            for cells, *_ in keys:
                if ext == "pdf":
                    cells[1] = cells[1].replace("−", "-")
            grid = [heading] + [cells for cells, *_ in keys]
            out[f"{name}_{ext}"] = (document(ext, grid, merge), keys)
    return out


LOCK_FILES = "75fae36eb6cf33e985ef2724a2faadec6e7ffa4936550a5836f1865158b4c3c2"


def fingerprint(inputs):
    h = sha256()
    for key, (data, _) in sorted(inputs.items()):
        h.update(key.encode() + b"\0" + sha256(data).digest())
    return h.hexdigest()


def main():
    p = argparse.ArgumentParser(
        description="Prepare with --parse APP --pdfium FILE, "
        "then compare with --before CLI --after CLI."
    )
    p.add_argument("folder", type=Path)
    for arg in ["parse", "pdfium", "before", "after"]:
        p.add_argument("--" + arg, type=Path)
    args = p.parse_args()
    if args.parse and not args.pdfium:
        p.error("Missing PDFium")
    if not args.before and (args.after or not args.parse):
        p.error("Missing --before")
    work = args.folder.resolve()
    cases = sources()
    if fingerprint(cases) != LOCK_FILES:
        raise ValueError("Changed cross-format controls")
    if args.parse:
        (work / "input").mkdir(parents=True)
        for key, (data, _) in cases.items():
            (work / "input" / (key + "." + key.split("_")[1])).write_bytes(data)
        subprocess.run(  # noqa: S603 - user supplies the trusted parser
            [
                args.parse.resolve(),
                "--library",
                work / "private",
                "parse",
                work / "input",
                "-o",
                work / "raw",
                "--create-output",
                "--pdfium",
                args.pdfium.resolve(),
                "--words",
                "--link-labels",
                "--furniture",
                "--jobs",
                "1",
                "--json",
            ],
            capture_output=True,
            check=True,
            timeout=120,
        )
    if not args.before:
        return
    log = (work / "raw/librarian-parse.jsonl").read_text().splitlines()
    events = [json.loads(line) for line in log]
    receipts = {e["name"]: e["result"] for e in events if e["status"] == "parsed"}
    if len(events) != len(cases) or set(receipts) != set(cases):
        raise ValueError("Incomplete parse")
    counts = {}
    for key, (src, gold) in cases.items():
        path = work / "raw" / (key + ".layout.json")
        raw = path.read_bytes()
        sha = blake3(raw).hexdigest()
        receipt = receipts[key]
        if (
            receipt["attempts"] != 1
            or receipt.get("note")
            or receipt.get("already_parsed")
            or receipt["layout_blake3"] != sha
            or receipt["source_blake3"] != blake3(src).hexdigest()
        ):
            raise ValueError("Unverified parse")
        (original,) = [e for e in json.loads(raw)["document"]["elements"] if e["role"] == "table"]
        counts[key] = {}
        for label, binary in [("before", args.before), ("after", args.after)]:
            if not binary:
                continue
            job = subprocess.run(  # noqa: S603 - user supplies trusted readers
                [binary.resolve(), "records", path, "--expect-layout", sha],
                capture_output=True,
                check=True,
                timeout=30,
            )
            view = json.loads(job.stdout)
            if view["layout_blake3"] != sha or view["source_blake3"] != receipt["source_blake3"]:
                raise ValueError("Unverified report")
            (table,) = view["tables"]
            if [c for r in table["records"] for c in r["cells"]] != original["cells"]:
                raise ValueError("Changed raw cells")
            counts[key][label], _ = compare(key.split("_")[0], gold, table)
    print(json.dumps({"key": LOCK_FILES, **counts}, indent=2))


if __name__ == "__main__":
    main()
