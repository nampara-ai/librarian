"""Pair Statistics Canada PDF publication pages with their HTML data tables."""

import argparse
import hashlib
import json
import re
import subprocess
import unicodedata
from itertools import groupby
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from lxml import html

MANIFEST = Path(__file__).with_name("canada.json")
PANEL = {
    "households": (["240426"], [5, 6]),
    "farm": (["240529", "250528"], [5]),
    "retail": (["240920", "241122", "241220", "250123", "250822"], [4, 5, 6]),
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fingerprint(obj):
    return sha(json.dumps(obj, sort_keys=True, separators=(",", ":")).encode())


def flatten(text):
    return "".join(re.findall(r"[a-z0-9%+.=-]", unicodedata.normalize("NFKD", text).casefold()))


def file(archive, date, table=None):
    name = f"t{table:03d}a-eng.htm" if table else f"dq{date}a-eng.pdf"
    dest = archive / (f"{date}-{table}.htm" if table else f"{date}.pdf")
    if not dest.exists():
        uri = f"https://www150.statcan.gc.ca/n1/daily-quotidien/{date}/{name}"
        dest.write_bytes(
            subprocess.check_output(
                [
                    "curl",
                    "-qfsSL",
                    "--max-time",
                    "60",
                    "--proto",
                    "=https",
                    "--max-filesize",
                    "5000000",
                    uri,
                ]
            )
        )
    return dest


def labels(element):
    return [" ".join("".join(c.itertext()).split()) for c in element]


def column_pieces(line):
    return [(m.end(), m[0]) for m in re.finditer(r"\S+(?: \S+)*", line)]


def check_headers(lines, periods, units, income):
    if any(units):
        distinct = [u for u, _ in groupby(units)]
        actual = [phrase for _, phrase in column_pieces(lines.pop())]
        if distinct != actual:
            raise ValueError("Unit mismatch")
    if income:
        parents, years = [[s for _, s in column_pieces(line)] for line in lines]
        if len(years) != 3 * len(parents):
            raise ValueError("Unexpected group widths")
        cols = [f"{parents[i // 3]} {s}" for i, s in enumerate(years)]
    else:
        anchors = column_pieces(lines[0])
        cols = [v for _, v in anchors]
        for line in lines[1:]:
            used = set()
            for end, fragment in column_pieces(line):
                distance = [abs(end - x) for x, _ in anchors]
                j = distance.index(min(distance))
                if distance[j] > 2 or j in used:
                    raise ValueError("Ambiguous continuation of printed header")
                cols[j] += " " + fragment
                used.add(j)
    if list(map(flatten, cols)) != list(map(flatten, periods)):
        raise ValueError("Printed periods differ from HTML")


def extract(family, table, raw, printed):
    (source,) = html.fromstring(raw).xpath("//table")
    (top,) = source.xpath(".//thead/tr")
    periods = labels(top)[1:]
    rows = [labels(row) for row in source.xpath(".//tbody/tr")]
    units = rows.pop(0)[1:] if rows[0][0] == "" else [""] * len(periods)
    income = family == "households" and table == 1
    if income:
        # The site flattens each heading to "year – parent". Restore print order.
        periods = [" ".join(reversed(v.split(" – "))) for v in periods]
    if len(set(periods)) != len(periods) or len(units) != len(periods):
        raise ValueError("Ambiguous HTML period")
    lines = [s.rstrip() for s in printed.split(f"Table {table}\n")[1].splitlines() if s.strip()]
    title_depth = 2 if family == "households" and table == 2 else 1
    first = next(
        i
        for i, line in enumerate(lines[title_depth:], title_depth)
        if flatten(rows[0][0]).startswith(flatten(line))
        or flatten(line).startswith(flatten(rows[0][0]))
    )
    check_headers(lines[title_depth:first], periods, units, income)
    vector_lines = lines[first:]
    body = flatten(" ".join(vector_lines))
    checked = []
    for name, *vals in rows:
        if not name or len(vals) != len(periods):
            raise ValueError("Unexpected source row")
        expected = flatten("".join([name, *vals]))
        if not body.startswith(expected):
            raise ValueError(f"Unverified print sequence at {name}")
        body = body[len(expected) :]
        parsed = []
        for s in vals:
            if s != "..." and not re.fullmatch(r"[+-]?(?:\d+|\d{1,3}(?:,\d{3})+)(?:\.\d+)?", s):
                raise ValueError("Unexpected amount")
            parsed.append(None if s == "..." else s.replace(",", ""))
        # Keep amount boundaries and signs in this second independent check.
        for i, line in enumerate(vector_lines):
            if line.replace(",", "").split()[-len(parsed) :] == [v or "..." for v in parsed]:
                vector_lines = vector_lines[i + 1 :]
                break
        else:
            raise ValueError("Unverified printed vector")
        checked.append([name, parsed])
    return dict(periods=periods, units=units, rows=checked)


def prepare(work):
    archive, pages = work / "archive", work / "pdfs"
    archive.mkdir(parents=True, exist_ok=True)
    pages.mkdir(exist_ok=True)
    key, sources = {}, {}
    for family, (dates, numbers) in PANEL.items():
        for date in dates:
            src = file(archive, date)
            sources[src.name] = sha(src.read_bytes())
            text = subprocess.check_output(
                ["pdftotext", "-q", "-layout", src, "-"], text=True
            ).split("\f")
            with pdf.open(src) as doc:
                for table, page in enumerate(numbers, 1):
                    companion = file(archive, date, table)
                    data = extract(family, table, companion.read_bytes(), text[page - 1])
                    sources[companion.name] = fingerprint(data)
                    stem = f"p{len(key):03d}"
                    dest = pages / (stem + ".pdf")
                    with pdf.open(src) as one:
                        one.select([page - 1])
                        one.save(dest, garbage=1, no_new_id=True)
                    with pdf.open(dest) as one:
                        raster = sha(doc[page - 1].get_pixmap().samples)
                        if len(one) != 1 or sha(one[0].get_pixmap().samples) != raster:
                            raise ValueError("Sliced page differs")
                    key[stem] = dict(
                        **data,
                        family=family,
                        date=date,
                        table=table,
                        page=page,
                        source_blake3=blake3(dest.read_bytes()).hexdigest(),
                        raster_sha256=raster,
                    )
    return key, dict(sources=sources, answers=fingerprint(key))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("work", type=Path)
    root = cli.parse_args().work
    truth, pins = prepare(root)
    if pins != json.loads(MANIFEST.read_bytes()):
        raise ValueError("Source or answer digest changed")
    (root / "truth.json").write_text(json.dumps(truth, sort_keys=True) + "\n")
