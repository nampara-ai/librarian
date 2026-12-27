"""Source-level sign-fragment stress tests. Run in a private directory.

Use Python 3.12 and blake3. Prepare and score with --help. The sign cases
are synthetic. Report unambiguous single-leaf signs, unsupported isolated
sign patterns and amount-free placeholders in different categories.
"""

import argparse
import json
import subprocess
from collections import Counter
from hashlib import sha256
from html import escape
from pathlib import Path

from blake3 import blake3


def render(split):
    # Layouts differ by grouping, count of leading columns, sign order and amounts.
    if split == "dev":
        first, label = False, "Office"
        prefixes = ["−$", "-£", "-$"]
        numbers = ["100", "320", "27.50"]
        dashes = ["−", "-"]
    else:
        first, label = True, "Location"
        prefixes = ["$−", "−€", "¥-", "£−", "− £", "$ -"]
        numbers = ["12,902", "15.99", "8,940.62"]
        dashes = ["−", "-", "–"]
    forms = (
        ("same", [("2025", 2)], prefixes),
        ("split", [("", 1), ("2025", 1)], prefixes),
        ("separate", [("2018", 1), ("2025", 1)], dashes),
        ("ambiguous", [("", 1), ("2025", 1)], dashes),
    )
    for name, headers, signs in forms:
        stub = [(label, 1)]
        independent = [("2022", 1)]
        heading = stub + (independent + headers if first else headers + independent)
        offset = 2 if first else 1
        other = 1 if first else 3
        rows = ['<html><head><meta charset="utf-8"></head><body><table><tr>']
        rows += [f'<th colspan="{n}">{s}</th>' for s, n in heading]
        rows.append("</tr>")
        keys = []
        for sign in signs:
            for i, digits in enumerate(numbers):
                cells = [""] * 4
                cells[0] = f"Area {len(keys) + 1}"
                cells[offset] = sign
                cells[offset + 1] = digits
                cells[other] = ("14.32", "19.00", "0.00")[i]
                rows += ["<tr>", *(f"<td>{escape(c)}</td>" for c in cells), "</tr>"]
                value = digits.replace(",", "")
                if "." not in value:
                    value += ".00"
                signed = name in ("same", "split")
                symbol = next((c for c in sign if c in "$£€¥"), None)
                expected = ("-" if signed else "") + value
                parts = [offset, offset + 1] if signed else [offset + 1]
                keys.append((cells, offset, other, expected, symbol, parts))
        rows.append("</table></body></html>")
        yield name, "".join(rows).encode(), keys


LOCK = {
    "dev": "e5c204c5b146fabdb6a00a78ee0c1be40ad76dc99f3f25cbdb4c46726c373732",
    "reserved": "e223464af8333fefcc40cc2a21b7421f6953e783bbcbf6f4d67e0e1358501b2a",
}


def digest(cases):
    data = sha256()
    for name, src, keys in cases:
        data.update(name.encode() + b"\0" + src + b"\0" + json.dumps(keys).encode())
    return data.hexdigest()


def compare(name, keys, t):
    counts = Counter(rows=len(keys))
    correct = set()
    if t["header_rows"] != 1 or len(t["records"]) != len(keys) + 1:
        raise ValueError("Changed table structure")
    for row, (cells, offset, other, signed, symbol, parts) in zip(
        t["records"][1:], keys, strict=True
    ):
        if [c["text"] for c in row["cells"]] != cells:
            raise ValueError("Unexpected source content")
        independent = [v for v in row["figures"] if v["col"] == other]
        counts["other_exact"] += int(
            len(independent) == 1
            and independent[0]["decimal"] == cells[other]
            and independent[0]["parts"] == [other]
            and independent[0]["header"] == [0, other]
        )
        counts["other_emitted"] += len(independent)
        proposals = [v for v in row["figures"] if v["col"] != other]
        counts["prefix_as_number"] += sum(v["col"] == offset for v in proposals)
        if not proposals:
            counts["withheld"] += 1
            continue
        if len(proposals) != 1 or proposals[0]["col"] != offset + 1:
            counts["misplaced"] += 1
            continue
        (f,) = proposals
        if f["decimal"] != signed:
            counts["wrong_value"] += 1
            counts["wrong_sign"] += f["decimal"].startswith("-") != signed.startswith("-")
            continue
        leaf = [0, offset if name == "same" else offset + 1]
        if f["symbol"] != symbol or f["parts"] != parts or f["header"] != leaf:
            counts["wrong_context"] += 1
            continue
        counts["exact"] += 1
        correct.add(row["row"])
    return counts, correct


def run(args):
    cases = list(render(args.split))
    if digest(cases) != LOCK[args.split]:
        raise ValueError("Unrecognized sign test")
    work = args.folder.resolve() / args.split
    if args.parse:
        (work / "input").mkdir(parents=True)
        for name, src, _ in cases:
            (work / "input" / (name + ".html")).write_bytes(src)
        subprocess.run(  # noqa: S603 - caller supplies the trusted parser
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
                "--furniture",
                "--link-labels",
                "--jobs",
                "1",
                "--json",
            ],
            capture_output=True,
            check=True,
            timeout=90,
        )
    if not args.before:
        return
    events = [
        json.loads(line) for line in (work / "raw/librarian-parse.jsonl").read_text().splitlines()
    ]
    receipts = {e["name"]: e["result"] for e in events if e["status"] == "parsed"}
    if len(events) != len(cases) or len(receipts) != len(cases):
        raise ValueError("Incomplete parse")
    counts = {}
    for name, src, keys in cases:
        path = work / "raw" / (name + ".layout.json")
        raw = path.read_bytes()
        sha = blake3(raw).hexdigest()
        receipt = receipts[name]
        if (
            receipt["attempts"] != 1
            or receipt.get("note")
            or receipt.get("already_parsed")
            or receipt["layout_blake3"] != sha
            or receipt["source_blake3"] != blake3(src).hexdigest()
        ):
            raise ValueError("Unverified source or layout")
        (original,) = [e for e in json.loads(raw)["document"]["elements"] if e["role"] == "table"]
        counts[name] = {}
        matches = {}
        for key, binary in [("before", args.before), ("after", args.after)]:
            if not binary:
                continue
            run = subprocess.run(  # noqa: S603 - caller supplies trusted record readers
                [binary.resolve(), "records", path, "--expect-layout", sha],
                capture_output=True,
                check=True,
                timeout=30,
            )
            report = json.loads(run.stdout)
            if (
                report["source_blake3"] != receipt["source_blake3"]
                or report["layout_blake3"] != sha
            ):
                raise ValueError("Unverified report")
            (t,) = report["tables"]
            if [c for r in t["records"] for c in r["cells"]] != original["cells"]:
                raise ValueError("Changed raw cells")
            counts[name][key], matches[key] = compare(name, keys, t)
        if args.after:
            counts[name]["gained"] = len(matches["after"] - matches["before"])
            counts[name]["lost"] = len(matches["before"] - matches["after"])
    print(json.dumps({"key": LOCK[args.split], **counts}, indent=2))


if __name__ == "__main__":
    p = argparse.ArgumentParser(
        description="Prepare with --parse APP --pdfium PATH, compare with --before CLI --after CLI."
    )
    p.add_argument("split", choices=LOCK)
    p.add_argument("folder", type=Path)
    for key in ("parse", "pdfium", "before", "after"):
        p.add_argument("--" + key, type=Path)
    args = p.parse_args()
    if (args.parse and not args.pdfium) or (not args.before and (not args.parse or args.after)):
        p.error("Missing source or reader")
    run(args)
