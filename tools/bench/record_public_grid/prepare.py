"""Build a pre-prediction freeze from rendered official sources. Run once."""

import hashlib
import json
import re
import subprocess
from decimal import Decimal
from pathlib import Path

import fitz


def sha(b):
    return hashlib.sha256(b).hexdigest()


def number(s):
    return str(
        Decimal(s.replace(",", "").replace("$", "").replace("(", "-").replace(")", ""))
    )


SOURCES = {
    "act": (
        "https://www.courts.act.gov.au/__data/assets/pdf_file/0003/2874450/Fees-Civil-2025-2026-MC-.pdf",
        "345b0c4557d25de4039df7895a091cd8d6a77f26b36af1175498ec7a9bbbdef8",
    ),
    "ohio": (
        "https://www.lsc.ohio.gov/assets/organizations/legislative-service-commission/files/2025-state-agency-fees-dps.pdf",
        "aa4437bd87c609d32f5c9cfa7cfa1447ac32b8c7e596bd2a55c7bbc226bb7ef9",
    ),
    "treasury": (
        "https://fiscal.treasury.gov/system/files/2026-03/FY-2025-Financial-Report-3-19-2025%28Final%29.pdf",
        "948c0aeac032d5bd6f6d1b1aef4aa80722a11924f506bfdc9b76a1423405bba6",
    ),
    "us": (
        "https://home.treasury.gov/system/files/266/Treasury-FY-2025-AFR.pdf",
        "ec6bebbb2bf64acef15b08c9c27d37f9c08481ae4a969d2686753f96c1a14ab2",
    ),
}
TRUTH = "c27e1daede6c9ffc97285c99468b49e69c34dfba7f0b36407557dc7661d5e90a"
src = dict(
    ohio=(
        5,
        "Ohio Legislative Service Commission, Department of Public Safety, Agency Fees, DPS-5 (2025-08-20)",
        ["Fee"],
        "USD",
        "All 13 fixed single fees. Two ranges and one unpriced row excluded.",
    ),
    act=(
        1,
        "ACT Magistrates Court, Civil jurisdiction fees effective 1 July 2025",
        ["Corporation", "Natural Person"],
        "AUD",
        "Six dual-price institution-of-proceedings rows before the tiered hearing-day schedule.",
    ),
    treasury=(
        72,
        "US Government, FY 2025 financial report, balance sheets, printed 65",
        ["2025", "2024"],
        "USD billions",
        "All two-period monetary rows including totals and negative net positions. 2024 is Restated.",
    ),
    us=(
        58,
        "US Department of the Treasury FY 2025 agency financial report, consolidated balance sheet, printed 56",
        ["2025"],
        "USD millions",
        "All single-period monetary asset rows including totals.",
    ),
)


def freeze():
    out = Path("input")
    out.mkdir(exist_ok=False)
    book = {"version": 1, "fitz": fitz.VersionBind, "sources": {}, "facts": []}
    for k, (p, title, heads, units, scope) in src.items():
        source = Path(k + ".pdf")
        url, digest = SOURCES[k]
        if sha(source.read_bytes()) != digest:
            raise ValueError(f"Source digest mismatch for {k}")
        outpdf = out / source.name
        doc = fitz.open(source)
        original = doc[p - 1]
        n = len(doc)
        words = len(original.get_text("words"))
        vectors = len(original.get_drawings())
        raster = sha(original.get_pixmap().samples)
        if n == 1:
            outpdf.write_bytes(source.read_bytes())
        else:
            doc.select([p - 1])
            outpdf.write_bytes(doc.tobytes(garbage=2, no_new_id=True))
        page = fitz.open(outpdf)
        assert len(page) == 1 and raster == sha(page[0].get_pixmap().samples)
        lines = subprocess.check_output(
            ["pdftotext", "-f", str(p), "-l", str(p), "-layout", str(source), "-"],
            text=True,
        ).splitlines()
        rows = []
        if k == "ohio":
            # Reconstruct wrapped descriptions from source lines and printed code column.
            # Preserve the manually verified freeze, excluding ranges and an unpriced fee.
            current = None
            for line in lines[2:]:
                if not line.strip():
                    break
                start = re.match(r"^(.+?)\s+\d{4}\.", line)
                if start:
                    fixed = re.search(r"\s(\$\d+\.\d\d)\s", line)
                    current = None
                    if fixed:
                        current = [start[1], fixed[1]]
                        rows.append(current)
                elif current:
                    space = "" if current[0].endswith("-") else " "
                    current[0] += space + line.strip()
        if k == "act":
            for line in lines[4:]:
                if not line.strip():
                    continue
                match = re.fullmatch(r"(.+?)\s+(\$[0-9,]+)\s+(\$[0-9,]+)\s*", line)
                if match:
                    if len(rows) == 6:
                        break
                    rows.append(list(match.groups()))
                else:
                    rows[-1][0] += " " + line.strip()
        if k in ("treasury", "us"):
            pattern = (
                r"(.+?)\s+([\d,.()]+)\s+([\d,.()]+)"
                if k == "treasury"
                else r"(.+?)\s+(?:\$\s+)?([\d,]+)"
            )
            for line in lines:
                match = re.fullmatch(pattern, line.strip())
                if (
                    match
                    and re.search(r"[a-zA-Z]", match[1])
                    and re.search(r",\d{3}|\.\d", match[2])
                ):
                    rows.append(list(match.groups()))
        assert len(rows) == dict(ohio=13, act=6, treasury=24, us=21)[k], (
            k,
            len(rows),
        )
        book["sources"][k] = dict(
            url=url,
            title=title,
            page=p,
            pages=n,
            scope=scope,
            units=units,
            columns=heads,
            source_sha256=sha(source.read_bytes()),
            page_sha256=sha(outpdf.read_bytes()),
            render_rgb72_sha256=raster,
            word_boxes=words,
            vector_paths=vectors,
            rows=len(rows),
        )
        for i, (label, *values) in enumerate(rows):
            for j, (header, val) in enumerate(zip(heads, values, strict=True)):
                book["facts"].append(
                    dict(
                        source=k,
                        row=i,
                        field=j,
                        label=label,
                        header=header,
                        display=val,
                        amount=number(val),
                    )
                )
        print(k, len(rows))
    data = (
        json.dumps(book, sort_keys=True, ensure_ascii=False, indent=2) + "\n"
    ).encode()
    if sha(data) != TRUTH:
        raise ValueError(f"Reference digest mismatch {sha(data)}")
    Path("truth.json").write_bytes(data)
    Path("LOCK").write_text(TRUTH + "\n")
    print("freeze", len(book["facts"]), sha(data))


if __name__ == "__main__":
    freeze()
