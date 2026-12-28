"""Reconstruct the eight-publication evaluation sample and verify its manual freeze.

Run python3 rehydrate.py OUTPUT_DIR. Requires Python 3.9+, curl and Poppler
pdftotext (tested version 25.03.0). Evaluation annotations must stay isolated
from the implementation under test. Credit Japanese source data to JAPAN
NATIONAL TOURISM ORGANIZATION (JNTO).
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess


# Header line indices, value lines, name span, two numeric spans, name wraps.
# Indices are zero-based in the selected page's Poppler -layout output.
# Spans are half-open Unicode character offsets. PDF page numbers start at 1.
TRUTH_SHA256 = "57a9c24f7759a849910e4556362c2d930d6a56d980c7d601ef2576ed08f72532"
SOURCES = {
    'ca': (
        'https://www.canada.ca/content/dam/fin/publications/fm-rf/2025/12/2025-12-eng.pdf',
        '1e83d994b5e4aed028418c953c201e1b1fb94b8c08980f030ff574d26e62f64f',
        'Canada Department of Finance, Fiscal Monitor',
        7,
        ((3,), [7,8,9,10,*range(12,18),19,21,22,23], (0,55), (91,104), (104,117), {19:(18,20)}),
        'Table 2. All 14 revenue rows, April to December dollar amounts, millions. One wrapped label.',
    ),
    'uk': (
        'https://assets.publishing.service.gov.uk/media/6874fa6f92691289bdb7d393/Public_Expenditure_Statistical_Analyses_2025.pdf',
        '4809113b30552d591daad323c3fbeaba1942ffaf3167ed27b05894de76df2ee1',
        'UK HM Treasury, Public Expenditure Statistical Analyses',
        22,
        ((3,), range(6,18), (0,71), (75,92), (92,106), {}),
        'Table 1.3. First 12 Resource DEL departmental groups, first two outturns, GBP millions.',
    ),
    'usa': (
        'https://www.bls.gov/news.release/archives/empsit_12042026.pdf',
        '85892784e40097d17ece39acc7b90834141530c9a669b4941c96eca9af325ca6',
        'US Bureau of Labor Statistics, Employment Situation',
        5,
        ((3,4), range(8,23), (0,110), (177,190), (190,201), {}),
        'Summary table B. First 15 employment change rows in thousands, first two monthly columns. Superscript footnote 1 omitted from {rows[6][0]}.',
    ),
    'hk': (
        'https://www.legco.gov.hk/yr2024/english/counmtg/papers/cm20240320-sp015-e.pdf',
        '22997cdd982c78626ce2ca8fb52f09026d3adc35196d0f940a641e6bbeb0546f',
        'Hong Kong Legislative Council, Revenue Estimates',
        9,
        ((4,), [8,10,12,14,16,18,20,23,25,27], (5,70), (70,85), (113,126), {23:(22,23)}),
        'Summary of Revenue Estimates. First 10 named heads. Actual and estimate, outer two columns, thousands. Head codes and footnote symbols omitted. Rendered page 989 confirms codes 1 through 6 despite additional digits in the text layer.',
    ),
    'nz': (
        'https://www.treasury.govt.nz/sites/default/files/2025-02/fsgnz-6mths-dec24.pdf',
        '69932bd514597be18b11b6a5fd0daac9b4f0cc0074e1917e7203f144a59437f1',
        'New Zealand Treasury, Crown financial statements',
        8,
        ((4,5), [10,11,12,13,14,16,18,19,20,21], (0,58), (59,74), (75,90), {}),
        'Table 2. All 10 monetary lines in millions, year to date. Excludes the three repeated percentage of GDP subrows. Parentheses indicate negative values. Footnote 5 omitted from {rows[4][0]}.',
    ),
    'jp': (
        'https://www.jnto.go.jp/news/_files/20260121_1615.pdf',
        '2d7519b9f1db26a43f495c5b4f2a5938bcaff94b313488421167dad1a99ee0b3',
        'Japan National Tourism Organization, Visitor Arrivals',
        3,
        ((4,6), range(7,19), (23,55), (58,80), (82,101), {}),
        'First 12 rows, December visitor counts in first two numeric columns. English printed Country/Area field used as label. Japanese year and month are stacked. Years repeat in annual columns.',
    ),
    'ire': (
        'https://enterprise.gov.ie/en/publications/publication-files/recent-trends-in-migration-flows-impacting-the-irish-labour-market.pdf',
        'd45e9501fcbfd1a5a5338166e8af5a1820eb5a6d1e7689e6ae01905f484a4e24',
        'Ireland Department of Enterprise, migration and permits',
        7,
        ((19,), [*range(23,34,2),*range(37,50,2)], (0,28), (115,123), (123,132), {}),
        'Table 1. All 13 rows of the migration and permits heat map, rightmost two years. Migration counts in thousands and permit counts in units.',
    ),
    'zat': (
        'https://www.tourism.gov.za/AboutNDT/Publications/Summary%20Analysis%20of%20Tourist%20Arrivals%20-%20December%202024.pdf',
        '2f1abdc3a657a7c822e5fd507f7dfad16d606526e4aecc0266d936adfad9dc1c',
        'South Africa Department of Tourism, tourist arrivals',
        4,
        ((5,6,7), [8,9,10,*range(12,19)], (0,20), (20,35), (35,51), {10:(10,11)}),
        'Table 2. All 10 regional rows, first two year columns with space-separated thousands. One wrapped label.',
    ),
}


def verify_or_write(path, data):
    if path.exists():
        if path.read_bytes() != data:
            raise ValueError(f"Unexpected file at {path}. Refusing to replace.")
    else:
        with path.open("xb") as out:
            out.write(data)


def get_pdf(path, url, digest):
    if path.exists():
        data = path.read_bytes()
    else:
        data = subprocess.check_output([
            "curl", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
            "--max-time", "90", "--max-filesize", "9500000", url,
        ])
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Source bytes differ from the frozen PDF at {url}")
    verify_or_write(path, data)


def transcribe(pdf, page, selection):
    lines = subprocess.check_output([
        "pdftotext", "-layout", "-f", str(page), "-l", str(page), str(pdf), "-"
    ]).decode("utf-8").splitlines()
    header_lines, body_lines, name, left, right, wraps = selection

    def read_cell(index, span):
        return " ".join(lines[index][slice(*span)].split())

    headers = []
    for span in (left, right):
        pieces = [read_cell(i, span) for i in header_lines]
        headers.append(" ".join(pieces).replace("- ", "-").rstrip("†"))

    rows = []
    for index in body_lines:
        parts = [read_cell(i, name) for i in wraps.get(index, (index,))]
        # These blocks have dot leaders and terminal footnote markers.
        label = " ".join(parts).rstrip(". #0123456789")
        rows.append([label, read_cell(index, left), read_cell(index, right)])
    return headers, rows


def main(directory):
    (directory / "pdfs").mkdir(parents=True, exist_ok=True)
    docs = []
    for key, spec in SOURCES.items():
        url, digest, family, page, selection, note = spec
        path = directory / "pdfs" / (key + ".pdf")
        get_pdf(path, url, digest)
        headers, rows = transcribe(path, page, selection)
        docs.append(dict(id=key, url=url, family=family, page=page,
                         headers=headers, rows=rows, note=note.format(rows=rows)))

    data = (json.dumps(docs, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    if hashlib.sha256(data).hexdigest() != TRUTH_SHA256:
        raise ValueError("Layout differs from the manual freeze. Check Poppler version.")
    verify_or_write(directory / "truth.json", data)
    count = sum(len(t["rows"]) for t in docs)
    print(f"Verified {len(docs)} PDFs, {count} rows, {2 * count} numeric cells.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    main(parser.parse_args().directory)
