"""Rebuild financial statement annotations in a local scratch directory.

Run python3 rehydrate.py DIRECTORY [--scan LOCAL.json]. With --scan, give
the ten manually transcribed rows as a JSON array of [label, first, second]
strings, preserving thousands commas. Omit --scan to render the block for
manual entry. The result must match the independently frozen digest in full.
Keep this evaluator isolated from the application.
"""
import argparse
import hashlib
import json
import re
from pathlib import Path
import subprocess

TRUTH_SHA256 = "1acd50c7f6b5c4900cc39718a2c0d0ef5d332e3f397b299d7a27db110633cffa"
SOURCES = {
    'r02': (
        'https://robinhood.org/wp-content/uploads/2026/09/2025-Robin-Hood-Foundation-FS.pdf',
        'a968bee2fc55fa89c2de9bd2207a3082429ee631576b428e32d67e91a7903514',
        'Robin Hood Foundation',
        6,
        ['2025', '2024'],
        (11, 22, [], None),
        'Statements of financial position, all assets through subtotal. Note references retained.',
    ),
    'r03': (
        'https://hiasfoundation.org/wp-content/uploads/HIAS-Foundation-Audited-Financial-Statements-12-31-25-Signed.pdf',
        '8528891ec04c3feae1ba2b9d6f05382d72e3da10849589f457b714141372cda8',
        'HIAS Foundation, Inc.',
        8,
        ['2025', '2024'],
        (23, 34, [31], None),
        'Statement of cash flows, ten successive priced rows covering end of operations through investing subtotal. Accounting negatives preserved.',
    ),
    'r04': (
        'https://www.lundinfoundation.org/wp-content/uploads/2026/07/LF_Financial-Statements-December-31-2025.pdf',
        '126f2bf0a9687010707965e62e4062f9c75c19bd657f8dc64c1c5aa7a5b8cd08',
        'Lundin Foundation',
        5,
        ['2025', '2024'],
        None,
        'Image-only statements. Non-consolidated statement of operations, all ten named general and administrative expenses before subtotal. US dollars. Manually read from rendered PDF.',
    ),
    'r05': (
        'https://cfnorthstate.org/wp-content/uploads/2025/12/FINAL-6-30-25-Community-Foundation-of-the-North-State-audited-financial-statements.pdf',
        'dc90d014d2e0aca8b585807b850a2f2a5f498a886b68d52fd4f4529792daacb9',
        'Community Foundation of the North State',
        5,
        ['2025', '2024'],
        (9, 20, [], None),
        'Statements of financial position, all assets through subtotal. One wrapped row with two amounts embedded in label.',
    ),
    'r07': (
        'https://www.picacreditunion.com/wp-content/uploads/Updated-Annual-Report-and-Income-Statement-2024-1.pdf',
        '5e717f1ea7a3b16af0b588c549bb048241209d00ab21961edea697b187c01aa6',
        'Picatinny Federal Credit Union',
        2,
        ['2024', '2023'],
        (22, 38, [], 73),
        'Left balance sheet, all eleven Loans rows including gross, allowance and net. A separate income statement occupies the right half.',
    ),
    'r12': (
        'https://www.fleetwoodbank.com/wp-content/uploads/2026/02/FB-2025-Annual-Report.pdf',
        '151de0fe8d3a501912f41a1edafd7fcf3d5b0ab3fdd467d821d8cfb5f07ee4b7',
        'Fleetwood Bank Corporation and Subsidiary',
        8,
        ['2025', '2024'],
        (10, 25, [], None),
        'Consolidated balance sheets, first twelve asset rows. Thousands. Two multiline rows include years and amounts in parentheticals.',
    ),
    'r13': (
        'https://www.integriscu.ca/wp-content/uploads/2025/04/2024_summary-financial-statement.pdf',
        'fd1c0d81238a02393b0633ffb84544d24f6c47e4466fe01da53af63e24fe187e',
        'Integris Credit Union',
        2,
        ['2024', '2023'],
        (5, 17, [], None),
        'First complete summary consolidated comprehensive income statement. Preserve printed typo. The last label and both amounts recur lower on the page.',
    ),
    'r16': (
        'https://www.oshawacu.com/assets/pdfs/OCCUSummaryFinancialStatements2023.pdf',
        '2249d720f5cbde584138cc4a9cbdd592ec38db412c6b861e1d051f6bab897efe',
        'Oshawa Community Credit Union Limited',
        3,
        ['2023', '2022'],
        (21, 28, [], None),
        'Summary statement of comprehensive income. Eight named expense rows between subheading and unlabeled subtotal.',
    ),
}


def load_pdf(path, url, checksum):
    if path.exists():
        data = path.read_bytes()
    else:
        data = subprocess.check_output([
            "curl", "-fsSL", "--proto", "=https", "--proto-redir", "=https",
            "--max-time", "90", "--max-filesize", "7000000", url,
        ])
    if hashlib.sha256(data).hexdigest() != checksum:
        raise ValueError(f"Source differs from frozen PDF at {url}")
    if not path.exists():
        with path.open("xb") as out:
            out.write(data)

def transcribe(lines, selection):
    first, last, excluded, clip = selection
    rows = []
    prefix = ""
    for index in range(first, last + 1):
        line = " ".join(lines[index][:clip].split())
        if not line or index in excluded:
            continue
        match = re.fullmatch(
            r"(.+?)\s+\$?\s*(\(?[\d,]+\)?)\s+\$?\s*(\(?[\d,]+\)?)", line
        )
        if match is None:
            prefix += line + " "
            continue
        label, one, two = match.groups()
        rows.append([prefix + label, one, two])
        prefix = ""
    return rows


def read_image(directory, pdf, scan):
    if scan is not None:
        return json.loads(scan.read_text(encoding="utf-8"))
    target = directory / "expense-block"
    subprocess.run([
        "pdftoppm", "-f", "5", "-l", "5", "-singlefile", "-r", "300",
        "-x", "325", "-y", "1130", "-W", "1920", "-H", "480", "-png",
        str(pdf), str(target)
    ], check=True)
    raise SystemExit(f"Transcribe {target}.png as ten rows in local JSON and rerun with --scan.")


def main(directory, scan):
    (directory / "pdfs").mkdir(parents=True, exist_ok=True)
    for name, (url, digest, *_) in SOURCES.items():
        load_pdf(directory / "pdfs" / (name + ".pdf"), url, digest)
    truth = []
    for name, spec in SOURCES.items():
        url, digest, family, page, headers, selection, note = spec
        pdf = directory / "pdfs" / (name + ".pdf")
        if selection is None:
            rows = read_image(directory, pdf, scan)
        else:
            data = subprocess.check_output([
                "pdftotext", "-layout", "-f", str(page), "-l", str(page), str(pdf), "-"
            ]).decode("utf-8")
            rows = transcribe(data.splitlines(), selection)
        truth.append(dict(id=name, url=url, family=family, page=page, headers=headers,
                          rows=rows, note=note))
    payload = (json.dumps(truth, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if hashlib.sha256(payload).hexdigest() != TRUTH_SHA256:
        raise ValueError("Reconstruction differs from manual freeze. Check --scan and Poppler version.")
    output = directory / "truth.json"
    if output.exists() and output.read_bytes() != payload:
        raise ValueError(f"Refusing to replace {output}")
    if not output.exists():
        with output.open("xb") as out:
            out.write(payload)
    print(f"Verified {len(truth)} PDFs, {sum(len(d['rows']) for d in truth)} paired rows.")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("--scan", type=Path)
    args = cli.parse_args()
    main(args.directory, args.scan)
