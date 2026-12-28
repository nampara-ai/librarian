"""Offline CLI regression for native PDF glyphs. Run in a fresh scratch folder."""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import random
import re
import subprocess
import tempfile
from unittest.mock import patch

from reportlab.pdfbase import pdfmetrics, ttfonts
from reportlab.pdfgen.canvas import Canvas

FONTS = ("DejaVuSerif", "NotoSansMath-Regular", "NotoSansSymbols-Regular")
SEED = 8430217
ROWS = 12


def extra(s):
    return "".join(ch for ch in s if ord(ch) > 0xFFFF)


def generate(folder, fonts):
    """Produce adjacent glyphs, deliberate repeats, monetary anchors and invalid pairs."""
    cmap = ttfonts.makeToUnicodeCMap

    def encode(name, subset):
        def utf16(match):
            char = chr(int(match[1], 16))
            return "<" + char.encode("utf-16-be").hex().upper() + ">"

        return re.sub(r"<([0-9A-F]{5,6})>", utf16, cmap(name, subset))

    rng = random.Random(SEED)
    cases = {}
    for family in FONTS:
        files = sorted(fonts.rglob(family + ".ttf"))
        if not files:
            raise FileNotFoundError(f"Missing {family}.ttf under {fonts}")
        font = ttfonts.TTFont(family, str(files[0]))
        pdfmetrics.registerFont(font)
        pool = sorted(cp for cp, gid in font.face.charToGlyph.items() if cp > 65535 and gid)
        chosen = iter(map(chr, rng.sample(pool, ROWS * 4)))
        path = folder / (family + ".pdf")
        canvas = Canvas(str(path), invariant=1, pagesize=(612, 792))
        expected = []
        for row in range(ROWS):
            amount = f"({2400 + row}.17)"
            seq = "".join(next(chosen) for _ in range(4))
            seq += seq[1]  # count and order, including duplicates
            y = 720 - 50 * row
            canvas.setFont("Helvetica", 12)
            canvas.drawString(40, y, amount)
            canvas.setFont(family, 13)
            canvas.drawString(160, y, seq)
            expected.append((amount, seq, y))
        with patch.object(ttfonts, "makeToUnicodeCMap", encode):
            canvas.save()
        reference = subprocess.check_output(["pdftotext", "-layout", str(path), "-"]).decode()
        if extra(reference) != "".join(seq for _, seq, _ in expected):
            raise ValueError(f"Independent source verification failed for {family}")
        cases[family] = expected

    # Put a high and low unit on two separate glyphs. They must never
    # become one character. Also exercise each half in isolation.
    def malformed(name, subset):
        text = encode(name, subset)
        for char, unit in (("X", "D835"), ("Y", "DC35")):
            source = f"<{subset.index(ord(char)):02X}> <{ord(char):04X}>"
            if source not in text:
                raise ValueError("Unexpected ReportLab CMap")
            text = text.replace(source, source.split()[0] + " <" + unit + ">")
        return text

    canvas = Canvas(str(folder / "malformed.pdf"), invariant=1, pagesize=(612, 792))
    canvas.setFont(FONTS[0], 14)
    for index, mark in enumerate(("XY", "X", "Y", "YX")):
        canvas.drawString(50, 700 - 50 * index, f"Item {index} {mark} ({8100 + index}.25)")
    with patch.object(ttfonts, "makeToUnicodeCMap", malformed):
        canvas.save()
    return cases


def check(folder, cases):
    report = {}
    for name, rows in cases.items():
        layout = json.loads((folder / (name + ".layout.json")).read_bytes())
        words = layout["pages"][0]["words"]
        markdown = (folder / (name + ".md")).read_text()
        desired = "".join(value for _, value, _ in rows)
        original = "".join(word["text"] for word in words)
        positioned = 0
        for amount, seq, baseline in rows:
            row = "".join(
                w["text"] for w in words
                if abs(w["bbox"]["y"] + w["bbox"]["h"] / 2 - (792 - baseline)) < 22
            )
            if row.count(amount) == 1 and extra(row) == seq and markdown.count(amount) == 1:
                positioned += 1
        report[name] = {
            "expected": len(desired),
            "matched_occurrences": sum((collections.Counter(desired) & collections.Counter(extra(markdown))).values()),
            "native_sequence": extra(original) == desired,
            "markdown_sequence": extra(markdown) == desired,
            "matched_rows": positioned,
            "passed": positioned == len(rows) and extra(original) == extra(markdown) == desired
                      and "\ufffd" not in original + markdown,
        }
    damaged = json.loads((folder / "malformed.layout.json").read_bytes())
    native = "".join(w["text"] for w in damaged["pages"][0]["words"])
    md = (folder / "malformed.md").read_text()
    anchors = [f"({8100 + index}.25)" for index in range(4)]
    report["malformed"] = {
        "unexpected_supplementary": len(extra(native)),
        "held_units": native.count("\ufffd"),
        "passed": all(not extra(s) and s.count("\ufffd") == 6 and
                      all(s.count(x) == 1 for x in anchors) for s in (native, md)),
    }
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--pdfium", type=Path, required=True)
    parser.add_argument("--fonts", type=Path, default=Path("/usr/share/fonts"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=".") as tmp:
        root = Path(tmp)
        inputs = root / "pdfs"
        inputs.mkdir()
        cases = generate(inputs, args.fonts)
        output = root / "out"
        subprocess.run([
            str(args.binary.resolve()), "--library", str(root / "library"), "parse", str(inputs),
            "-o", str(output), "--create-output", "--words", "--json", "--jobs", "1",
            "--pdfium", str(args.pdfium.resolve()),
        ], check=True, stdout=subprocess.DEVNULL, env=dict(os.environ, PATH="/nonexistent"))
        report = check(output, cases)
        result = {
            "binary_sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest(),
            "seed": SEED,
            "cases": report,
            "passed": all(item["passed"] for item in report.values()),
        }
        print(json.dumps(result, indent=2))
        return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
