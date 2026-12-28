"""Cross-check PDF records against dated Federal Reserve statistical release HTML.

See frb_records.md for scope, reproducing the frozen sample and interpreting recall.
"""

import argparse
import hashlib
import json
import re
import subprocess
import time
import unicodedata
from collections import Counter
from decimal import Decimal
from pathlib import Path

import blake3
import pymupdf as pdf
from lxml.html import parse

TRUTH = "d6899f15520ee8375f7a9090ffe09dadfd93c4dad6ab93d851f9ec0528a3a0bb"
MANIFEST = Path(__file__).with_suffix(".json")
SIGN = str.maketrans("−﹣－", "---")
MISSING = {"...", "n.a."}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fingerprint(data):
    return sha(json.dumps(data, sort_keys=True, separators=(",", ":")).encode())


def squash(value):
    return re.sub("[^a-z0-9]", "", unicodedata.normalize("NFKC", value).casefold())


def label(value):
    """Ignore a leading account number and trailing footnote numbers."""
    value = unicodedata.normalize("NFKC", value).strip()
    value = re.sub(r"^\d+\s+(?=[a-zA-Z])", "", value)
    return re.sub(r"\d+$", "", squash(value))


def header(value):
    """Fold the hierarchy without dropping years. Ignore r/p revision marks."""
    value = re.sub(r"(?i)(jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[rp]\b", r"\1", value)
    return squash(re.sub(r"(?<=[0-9])\s*[rp]\b|\b[rp]\b", "", value.casefold()))


def numeric(value):
    value = "".join(value.translate(SIGN).split()).replace(",", "")
    if value in MISSING:
        return None
    if not re.fullmatch(r"[+-]?\d+(?:\.\d+)?", value):
        raise ValueError("Unrecognized numeric string")
    number = Decimal(value)
    return format(number.normalize(), "f") if number else "0"


def text(cell):
    return " ".join(cell.text_content().split())


def hierarchy(rows):
    """Expand source HTML row and column spans before joining header levels."""
    used = set()
    out = {}
    for y, row in enumerate(rows):
        x = 0
        for c in row:
            while (x, y) in used:
                x += 1
            width = int(c.get("colspan", 1))
            height = int(c.get("rowspan", 1))
            for col in range(x, x + width):
                out.setdefault(col, []).append(text(c))
                for line in range(y, y + height):
                    if (col, line) in used:
                        raise ValueError("Overlapping spans")
                    used.add((col, line))
            x += width
    return [header(" ".join(out[i])) for i in range(len(out))]


def schedules(series, html):
    tables = parse(str(html)).findall(".//table")
    offset = {"g19": 0, "h41": 1, "h8": 0}[series]
    heads = {"g19": (2, 2), "h41": (3, 3), "h8": (1, 2)}[series]
    stub = 2 if series == "h8" else 1
    for schedule, depth in enumerate(heads):
        htmlrows = tables[offset + schedule].xpath(".//tr")
        paths = hierarchy(htmlrows[:depth])[stub:]
        if not all(paths) or len(set(paths)) != len(paths):
            raise ValueError("Missing or duplicate source header")
        pages = [[]]
        if series == "h8" and schedule == 1:
            pages.append([])
        for row in htmlrows[depth:]:
            if len(row) <= 1 or not any(text(c) for c in row):
                continue
            if len(row) != len(paths) + stub:
                raise ValueError("Unexpected number of columns")
            side = label(text(row[stub - 1]))
            cells = [numeric(text(c)) for c in row[stub:]]
            if not side:
                raise ValueError("Empty source label")
            page_no = int(len(pages) == 2 and int(text(row[0])) >= 34)
            pages[page_no].append([side, cells])
        for page in pages:
            yield {"headers": paths, "body": page}


def check_lines(path, truth):
    """Check for complete ordered amount vectors and stubs in original print."""
    lines = subprocess.check_output(["pdftotext", "-layout", path, "-"], text=True).splitlines()
    n = len(truth["headers"])
    seen = set()
    misses = []
    for side, cells in truth["body"]:
        for i, line in enumerate(lines):
            if i in seen:
                continue
            raw = re.sub(r"(?<!\S)([+-])\s+(?=\d)", r"\1", line.translate(SIGN))
            pieces = raw.split()
            if len(pieces) < n:
                continue
            try:
                amounts = [numeric(v) for v in pieces[-n:]]
            except ValueError:
                continue
            if amounts != cells:
                continue
            prefix = " ".join(lines[max(i - 3, 0) : i] + pieces[:-n])
            if label(prefix).endswith(side):
                seen.add(i)
                break
        else:
            misses.append(side)
    return misses


def verified(data, dest, expected):
    if sha(data) == expected:
        return True
    if dest.suffix != ".html":
        return False
    # Header script and CSS tags carry request-specific worker IDs. Pin all
    # original HTML table tags and contents byte-for-byte in document order.
    pinned = json.loads(MANIFEST.with_name("frb_tables.json").read_text())
    chunks = re.findall(rb"<table\b[^>]*>.*?</table\s*>", data, re.I | re.S)
    return sha(b"\x00".join(chunks)) == pinned[dest.name]


def fetch(folder, spec, extension):
    family, stamp = spec["series"], spec["release"]
    dest = folder / f"{family}-{stamp[:4]}.{extension}"
    if not dest.exists():
        base = f"https://www.federalreserve.gov/releases/{family}/{stamp}/"
        url = base + (f"{family}.pdf" if extension == "pdf" else "")
        data = subprocess.check_output(
            [
                "curl",
                "-qfsSL",
                "--max-time",
                "60",
                "--proto",
                "=https",
                "--max-filesize",
                "5000000",
                url,
            ]
        )
        if not verified(data, dest, spec[extension]):
            raise ValueError(f"Archive changed for {dest.name}")
        dest.write_bytes(data)
    if not verified(dest.read_bytes(), dest, spec[extension]):
        raise ValueError(f"Invalid file for {dest.name}")
    return dest


def prepare(work):
    inputs = work / "archive"
    pages = work / "pages"
    for folder in [inputs, pages]:
        folder.mkdir(parents=True, exist_ok=True)
    manifest = json.loads(MANIFEST.read_text())
    truth = {}
    for spec in manifest:
        src = fetch(inputs, spec, "pdf")
        table = fetch(inputs, spec, "html")
        family = spec["series"]
        with pdf.open(src) as doc:
            for idx, ans in enumerate(schedules(family, table)):
                key = f"p{len(truth):03d}"
                j = spec["first"] - 1 + idx
                dest = pages / f"{key}.pdf"
                with pdf.open(src) as single:
                    single.select([j])
                    single.save(dest, garbage=1, no_new_id=True)
                with pdf.open(dest) as single:
                    if sha(single[0].get_pixmap().samples) != sha(doc[j].get_pixmap().samples):
                        raise ValueError("Page slice render differs from source")
                misses = check_lines(dest, ans)
                if misses:
                    raise ValueError("Source rows failed print verification")
                truth[key] = {
                    "family": family,
                    "release": spec["release"],
                    "file": sha(dest.read_bytes()),
                    **ans,
                }
    if fingerprint(truth) != TRUTH:
        raise ValueError("Source or extraction environment differs from frozen truth")
    (work / "truth.json").write_text(json.dumps(truth, sort_keys=True) + "\n")


def predictions(tables):
    """Read declared record links. Gold never determines which labels or columns to use."""
    for table in tables:
        paths = {c["col"]: header(" ".join(c.get("path") or [])) for c in table["columns"]}
        for row in table["records"]:
            label_col = row.get("label_col")
            side = next((label(c["text"]) for c in row["cells"] if c["col"] == label_col), "")
            fields = []
            for f in sorted(row.get("figures", []), key=lambda v: v["col"]):
                if label_col is not None and f["col"] <= label_col:
                    continue
                fields.append((paths.get(f["col"], ""), numeric(f["decimal"])))
            if fields:
                yield side, fields


def keys(side, fields, totals, *, unique):
    seq = tuple(v for _, v in fields if v is not None)
    if not seq:
        return
    totals["ordered_values"][seq] += 1
    if side:
        totals["label_vector"][side, seq] += 1
    for path, v in fields:
        if v is None:
            continue
        if side:
            totals["label_value"][side, v] += 1
        if path:
            totals["path_value"][path, v] += 1
        if side and path and unique:
            totals["exact"][side, path, v] += 1


def counters():
    return {
        k: Counter()
        for k in (
            "exact",
            "label_vector",
            "ordered_values",
            "label_value",
            "path_value",
            "cell_tail",
            "header",
        )
    }


def raw_values(row):
    """Rightmost contiguous numeric and missing-value cells, before record inference."""
    values = []
    for c in sorted(row["cells"], key=lambda c: c["col"], reverse=True):
        try:
            value = numeric(c["text"])
        except ValueError:
            break
        values.append(value)
    return tuple(reversed(values))


def compare(ref, tables):
    want, got = counters(), counters()
    counts = Counter(side for side, _ in ref["body"])
    for side, cells in ref["body"]:
        keys(side, list(zip(ref["headers"], cells, strict=True)), want, unique=counts[side] == 1)
        want["cell_tail"][tuple(cells)] += 1
    want["header"].update(ref["headers"])
    for table in tables:
        got["header"].update(header(" ".join(c.get("path") or [])) for c in table["columns"])
        got["cell_tail"].update(raw_values(row) for row in table["records"])
    assignments = {}
    for side, fields in predictions(tables):
        keys(side, fields, got, unique=True)
        for path, v in fields:
            assignments.setdefault((side, path), []).append(v)
    stats = Counter(unassigned=0, wrong=0, opposite_sign=0, multiple=0)
    stats["pages"] = 1
    stats["tables"] = len(tables)
    stats["printed_rows"] = len(ref["body"])
    for side, path, v in want["exact"]:
        assigned = assignments.get((side, path), [])
        if not assigned:
            stats["unassigned"] += 1
        elif len(assigned) > 1:
            stats["multiple"] += 1
        elif assigned[0] != v:
            stats["wrong"] += 1
            if v != "0" and Decimal(assigned[0]) == -Decimal(v):
                stats["opposite_sign"] += 1
        if assigned != [v]:
            got["exact"][side, path, v] = 0
    hit = {}
    for k in want:
        hit[k] = want[k] & got[k]
        stats[k] = hit[k].total()
        stats[k + "_n"] = want[k].total()
    if sum(stats[k] for k in ("unassigned", "multiple", "wrong", "exact")) != stats["exact_n"]:
        raise ValueError("Assignment counts do not sum to gold")
    return stats, hit


def digest(path):
    return blake3.blake3(path.read_bytes()).hexdigest()


def run_engine(binary, pdfium, out, work, truth):
    layouts = out / "layouts"
    out.mkdir(parents=True)
    before = sha(binary.read_bytes())
    t = time.perf_counter()
    args = [
        str(binary),
        "--library",
        str(out / "library"),
        "parse",
        str(work / "pages"),
        "--plain",
        "--furniture",
        "--words",
        "--jobs",
        "1",
        "--create-output",
        "--pdfium",
        str(pdfium),
        "-o",
        str(layouts),
        "--json",
    ]
    with (out / "parse.jsonl").open("wb") as log:
        subprocess.run(args, check=True, stdout=log, timeout=600)
    parse = time.perf_counter() - t
    events = [
        json.loads(line) for line in (layouts / "librarian-parse.jsonl").read_text().splitlines()
    ]
    ids = [Path(event["name"]).stem for event in events]
    if Counter(ids) != Counter(truth.keys()):
        raise ValueError("Expected exactly one parse event per source")
    matched = {}
    totals = {group: Counter() for group in ["all", "g19", "h41", "h8"]}
    for key, event in zip(ids, events, strict=True):
        ref = truth[key]
        if event["status"] == "parsed":
            result = event["result"]
            layout = layouts / f"{key}.layout.json"
            if (
                result.get("already_parsed")
                or result["attempts"] != 1
                or result["pages"] != 1
                or result["ocr_pages"] != 0
                or result["structure_pages"] != 0
                or result.get("note")
                or digest(layout) != result["layout_blake3"]
                or json.loads(layout.read_bytes())["source_blake3"] != result["source_blake3"]
                or digest(work / "pages" / f"{key}.pdf") != result["source_blake3"]
            ):
                raise ValueError("Manifest/layout/source binding mismatch")
            cmd = [str(binary), "records", str(layout), "--expect-layout", result["layout_blake3"]]
            data = subprocess.check_output(cmd, timeout=60)
            (out / f"{key}.json").write_bytes(data)
            tables = json.loads(data)["tables"]
        else:
            tables = []
        stats, matched[key] = compare(ref, tables)
        stats["failed_pages"] = int(event["status"] != "parsed")
        for group in ("all", ref["family"]):
            totals[group].update(stats)
    report = {
        "engine_sha256": sha(binary.read_bytes()),
        "parse_s": round(parse, 4),
        "wall_s": round(time.perf_counter() - t, 4),
        "summary": totals,
    }
    if before != report["engine_sha256"]:
        raise ValueError("Binary changed during measurement")
    (out / "report.json").write_text(json.dumps(report, sort_keys=True, indent=2) + "\n")
    return report, matched


def paired(truth, previous, current):
    totals = {group: Counter() for group in ["all", "g19", "h41", "h8"]}
    for key, ref in truth.items():
        for metric, after in current[key].items():
            before = previous[key][metric]
            for group in ("all", ref["family"]):
                counts = totals[group]
                counts[metric + "_gained"] += (after - before).total()
                counts[metric + "_lost"] += (before - after).total()
                counts[metric + "_better_pages"] += int(after.total() > before.total())
                counts[metric + "_worse_pages"] += int(after.total() < before.total())
    return totals


def score(work, output, pdfium, engines):
    truth = json.loads((work / "truth.json").read_text())
    if fingerprint(truth) != TRUTH:
        raise ValueError("Reference differs from freeze")
    for key, ref in truth.items():
        if sha((work / "pages" / f"{key}.pdf").read_bytes()) != ref["file"]:
            raise ValueError("Page input differs from freeze")
    if {p.name for p in (work / "pages").iterdir()} != {f"{k}.pdf" for k in truth}:
        raise ValueError("Stray file in input directory")
    output.mkdir(parents=True)
    report = {
        "truth_sha256": TRUTH,
        "pdfium_sha256": sha(pdfium.read_bytes()),
        "source_sha256": sha(Path(__file__).read_bytes()),
        "manifest_sha256": sha(MANIFEST.read_bytes()),
        "runs": {},
    }
    cache = {}
    for name, binary in engines:
        if not re.fullmatch("[a-zA-Z0-9_-]+", name) or name in cache:
            raise ValueError("Choose distinct simple engine names")
        details, matches = run_engine(Path(binary).resolve(), pdfium, output / name, work, truth)
        details["vs"] = {old: paired(truth, hits, matches) for old, hits in cache.items()}
        cache[name] = matches
        report["runs"][name] = details
        (output / "report.json").write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
        print(name, dict(details["summary"]["all"]), flush=True)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("work", type=Path)
    args.add_argument("--output", type=Path)
    args.add_argument("--pdfium", type=Path)
    args.add_argument("--engine", nargs=2, action="append", metavar=("ID", "BINARY"))
    opt = args.parse_args()
    work = opt.work.resolve()
    if opt.engine:
        if not opt.pdfium or not opt.output:
            args.error("Scoring needs --pdfium and an unused --output directory")
        score(work, opt.output.resolve(), opt.pdfium.resolve(), opt.engine)
    else:
        prepare(work)
        print(f"Verified print, publisher HTML and frozen page bytes for {TRUTH}")


if __name__ == "__main__":
    main()
