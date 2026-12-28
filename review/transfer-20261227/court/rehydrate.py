"""Recover fee-schedule evaluation data from hash-pinned PDFs.

Run in a scratch directory with python3 /path/to/rehydrate.py OUTPUT_DIR.
Poppler pdftotext 25.03.0, curl and Python 3.9+ were used. Layout coordinates
are evaluation annotations. Keep them isolated from the program under test.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

# Frozen manual transcription digest and ordered PDF specifications.
TRUTH_SHA256 = "5f47f35eed24f620a288dc2f1018e774c3c9d66b9abca2a3940916c568e2ed2c"
SOURCES = {
    'f01': (
        'https://www.traviscountytx.gov/images/district_clerk/Docs/Travis-County-District-Clerk-Filing-Fees-2026.pdf',
        'd61ffb1d139b4abc2440653179a290b0921152a32d8d6989ba1206c0367df887',
        'Travis County TX district clerk',
        1,
        (5, 14, 0, None, None, [], 10),
        'First ten civil fee components, ending immediately before subtotal.',
    ),
    'f05': (
        'https://www.tiogacountypa.us/getmedia/82768259-523f-4293-90f8-f0d6e511493d/Tioga-County-Prothonotary-Fee-Schedule.pdf',
        'c965574644c97c73e0f4d7bb09980e344194be7eee34afa06d8ab389dffed70f',
        'Tioga County PA prothonotary',
        1,
        (15, 43, 50, None, None, [], 15),
        'Right column, all fifteen Judgment Fees on page. Terminal colons trimmed, spelling preserved.',
    ),
    'f06': (
        'https://perryco.org/wp-content/uploads/2025/11/Copy-of-January-1-2026-Fee-Schedule.pdf',
        'ce6a8659dd04b3c5ae5bfb29183f76492afa78ba6000e2de0e23e2b7999cca73',
        'Perry County PA prothonotary',
        2,
        (14, 21, 0, None, None, [], 8),
        'All eight Judgments rows between section heading and Liens.',
    ),
    'f08': (
        'https://www.chesco.org/DocumentCenter/View/73957/Prothonotary-Fees',
        'fc0c1dad28ef7a992e97d1b22bc7f30a2a89e1675b96449ad1d4674972119f3f',
        'Chester County PA prothonotary',
        1,
        (21, 47, 88, 177, None, [], 16),
        'Middle column, first sixteen Judgments and Liens rows. Dotted leaders omitted.',
    ),
    'f09': (
        'https://www.casscountymn.gov/AgendaCenter/ViewFile/Item/6770?fileID=13025',
        '9faa93255e16332f2b43a520a05b03e0be8e8821951a18e0beb4c64422216ff6',
        'Cass County MN annual licenses',
        2,
        (45, 57, 0, None, None, [], 13),
        'First thirteen Liquor, Beer, and Miscellaneous License Fees. Rightmost county fee is target. Parenthetic state fee in row 8 forms part of the description.',
    ),
    'f12': (
        'https://bigstonecounty.gov/wp-content/uploads/2025/02/2025-Fee-Schedule-by-Dept.pdf',
        'b4eaeee3d1c8adda27d4f649de3cf108a8fb08794a82e067affec6666c4ecbd7',
        'Big Stone County MN environmental permits',
        3,
        (17, 31, 0, None, None, [], 15),
        'All fifteen Environmental Permits rows on page.',
    ),
    'f14': (
        'https://www.courts.oregon.gov/Documents/2026_CircuitFeeSchedule_public_eff-2026-01-01.pdf',
        '9db4d3e2071c295077ceeac035b5b3f84225422c89349f2d37d3e9bb4db34f4a',
        'Oregon circuit court fees',
        10,
        (2, 13, 0, None, 73, [10, 12], 8),
        'First eight priced rows in order, across Civil Drug Forfeiture and Garnishments. Join continuations in first column, skip statutory authority column, use Total Fee. Keep $0.',
    ),
    'f17': (
        'https://www.sandiego.gov/sites/default/files/2025-06/fy26-user-fee-schedule.pdf',
        '21a836b01c3a4c9bd8aeeb751d740317136d5ed07d58f0de25cd41a478e37116',
        'City of San Diego CA user fees',
        1,
        (6, 13, 39, None, None, [], 8),
        'All eight Adoptions rows. Use Fee Title and FY 2026 Current Fee, omitting program and per-unit suffix. Two short titles are substrings of a later title.',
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


def transcribe(pdf, page, selection):
    first, last, left, right, title_width, continuations, expected = selection
    lines = subprocess.check_output([
        "pdftotext", "-layout", "-f", str(page), "-l", str(page), str(pdf), "-"
    ]).decode("utf-8").splitlines()
    rows = []
    for j in range(first, last + 1):
        cell = lines[j][left:right].strip()
        if j in continuations:
            rows[-1][0] += " " + cell
        elif "$" in cell:
            label, amount = cell.rsplit("$", 1)
            if title_width:
                label = lines[j][:title_width]
            label = " ".join(label.rstrip(":.… ").split())
            rows.append([label, amount.split()[0]])
    if len(rows) != expected:
        raise ValueError(f"Layout drift at {pdf}. Check Poppler version.")
    return rows


def main(directory):
    (directory / "pdfs").mkdir(parents=True, exist_ok=True)
    truth = []
    for name, spec in SOURCES.items():
        url, digest, family, page, selection, note = spec
        pdf = directory / "pdfs" / (name + ".pdf")
        load_pdf(pdf, url, digest)
        rows = transcribe(pdf, page, selection)
        truth.append(dict(id=name, url=url, family=family, page=page, rows=rows, note=note))
    payload = (json.dumps(truth, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if hashlib.sha256(payload).hexdigest() != TRUTH_SHA256:
        raise ValueError("Reconstruction differs from manual freeze. Check Poppler version.")
    output = directory / "truth.json"
    if output.exists() and output.read_bytes() != payload:
        raise ValueError(f"Refusing to replace {output}")
    if not output.exists():
        with output.open("xb") as out:
            out.write(payload)
    print(f"Verified {len(truth)} PDFs, {sum(len(d['rows']) for d in truth)} amounts.")


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    main(cli.parse_args().directory)
