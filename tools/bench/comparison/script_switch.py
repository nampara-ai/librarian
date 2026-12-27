#!/usr/bin/env python3
"""Synthetic single-sheet scan controls for OCR script selection.

    python3 script_switch.py make trial
    # Parse trial/input with --words --ocr=selective, writing to output.
    python3 script_switch.py score trial output > report.json

Each of the 16 sheets pairs one of four prefixes with one of four suffixes.
Rows 1-50 and 51-64 are pixel-identical to their respective single-script
controls. The variant --faded resamples the prefix only. A 50-row prefix
targets a 48-region OCR batch. Detection may split or merge printed lines.

The score uses every visible word, assigned by vertical center to a fixed
row. Read rows in script direction and calculate case-sensitive character
edit distance after NFC and whitespace normalization. Empty rows count
as deletions. Extra words count against the closest row. The measurement
concerns positioned OCR words, independent of Markdown reconstruction.
"""
import argparse
import hashlib
import itertools
import json
import random
import unicodedata
from io import BytesIO
from pathlib import Path

# 64 different sentences per language, printed in a fixed shuffled order.
CLAUSES = {
    "en": (
        "The clerk|The witness|The officer|The judge",
        "checked|reviewed|copied|signed",
        "the petition|the report|the letter|the statement",
    ),
    "el": (
        "Ο υπάλληλος|Ο μάρτυρας|Ο δικηγόρος|Ο δικαστής",
        "έλεγξε|διάβασε|αντέγραψε|υπέγραψε",
        "την αίτηση|την έκθεση|την επιστολή|τη δήλωση",
    ),
    "ru": (
        "Секретарь|Свидетель|Адвокат|Судья",
        "проверил|прочитал|скопировал|подписал",
        "заявление|отчет|письмо|протокол",
    ),
    "ar": (
        "راجع|قرأ|نسخ|وقع",
        "الكاتب|الشاهد|المحامي|القاضي",
        "الطلب|التقرير|الرسالة|البيان",
    ),
}
LINES, SWITCH, PITCH, MARGIN, WIDTH = 64, 50, 44, 64, 1800
HEIGHT = LINES * PITCH + 2 * MARGIN
BREAK = MARGIN + SWITCH * PITCH
DEFAULT_FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def sentences(lang):
    clauses = (row.split("|") for row in CLAUSES[lang])
    rows = [" ".join(s) for s in itertools.product(*clauses)]
    random.Random(823765).shuffle(rows)  # noqa: S311 - Reproducible benchmark sampling.
    if len(set(rows)) != LINES:
        raise ValueError("Missing or repeated sentences")
    return rows


def make(args):
    import fitz
    import PIL
    from PIL import Image, ImageDraw, ImageFont, features

    if not features.check("raqm"):
        raise RuntimeError("Pillow with libraqm required for Arabic shaping")
    font = ImageFont.truetype(str(args.font), 32, layout_engine=ImageFont.Layout.RAQM)
    panels = {}
    for lang in CLAUSES:
        image = Image.new("L", (WIDTH, HEIGHT), 255)
        draw = ImageDraw.Draw(image)
        for i, row in enumerate(sentences(lang)):
            x0, y0, x1, y1 = draw.textbbox((0, 0), row, font=font)
            if x1 - x0 > WIDTH - 2 * MARGIN or y1 - y0 > PITCH - 4:
                raise ValueError("Font exceeds row bounds")
            xy = ((WIDTH - x1 - x0) // 2, MARGIN + i * PITCH + (PITCH - y1 - y0) // 2)
            draw.text(xy, row, font=font, fill=18)
        top = image.crop((0, 0, WIDTH, BREAK))
        if args.faded:
            top = top.resize((WIDTH // 3, BREAK // 3), Image.Resampling.BOX).resize(
                top.size, Image.Resampling.BILINEAR).point(lambda p: 105 + p * 150 / 255)
        panels[lang] = top, image.crop((0, BREAK, WIDTH, HEIGHT))

    dest = args.root / "input"
    dest.mkdir(parents=True, exist_ok=False)
    pages = {}
    for first, last in itertools.product(CLAUSES, repeat=2):
        img = Image.new("L", (WIDTH, HEIGHT))
        img.paste(panels[first][0], (0, 0))
        img.paste(panels[last][1], (0, BREAK))
        buf = BytesIO()
        img.save(buf, format="PNG")
        name = f"{first}-{last}"
        path = dest / (name + ".pdf")
        with fitz.open() as doc:
            page = doc.new_page(width=WIDTH / 3, height=HEIGHT / 3)
            page.insert_image(page.rect, stream=buf.getvalue())
            doc.save(path, no_new_id=True, deflate=True)
        pages[name] = sha(path)
    manifest = dict(faded=args.faded, pymupdf=fitz.VersionBind, pillow=PIL.__version__,
                    font_sha256=sha(args.font), pages=pages, labels={k: sentences(k) for k in CLAUSES})
    (args.root / "manifest.json").write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
                                            encoding="utf8")


def edits(ref, seen):
    """Unit-cost insertion, deletion and substitution. No post hoc remapping."""
    if ref == seen:
        return 0
    prev = list(range(len(seen) + 1))
    for i, a in enumerate(ref):
        row = [i + 1]
        for j, b in enumerate(seen):
            row.append(min(row[-1] + 1, prev[j+1] + 1, prev[j] + (a != b)))
        prev = row
    return prev[-1]


def observed(layout, first, last):
    doc = layout["document"]
    [page] = layout["pages"]
    [summary] = doc["pages"]
    stats = doc["stats"]
    if (stats["duplicated_words"] or stats["unassigned_words"] or
            stats["chars_in"] != stats["chars_out"] + stats["hyphens_removed"] or
            len(page["words"]) != summary["words"]):
        raise ValueError("Word accounting failure")
    groups = [[] for _ in range(LINES)]
    for w in page["words"]:
        if w.get("excluded") is not None:
            continue
        box = w["bbox"]
        center = (box["y"] + box["h"] / 2) * HEIGHT / summary["height"]
        i = max(0, min(LINES - 1, int((center - MARGIN) // PITCH)))
        groups[i].append((box["x"] + box["w"] / 2, w["text"]))
    for i, words in enumerate(groups):
        lang = first if i < SWITCH else last
        words.sort(key=lambda pair: pair[0], reverse=(lang == "ar"))
        text = " ".join(s for _, s in words)
        yield unicodedata.normalize("NFC", " ".join(text.split()))


def score(args):
    meta_path = args.root / "manifest.json"
    meta = json.loads(meta_path.read_text(encoding="utf8"))
    expected = {f"{a}-{b}" for a, b in itertools.product(CLAUSES, repeat=2)}
    outputs = {p.name.removesuffix(".layout.json") for p in args.output.glob("*.layout.json")}
    if expected != outputs or expected != set(meta["pages"]):
        raise ValueError("Expected all 16 layouts and manifest entries")
    sums = {}
    for name in sorted(expected):
        if sha(args.root / "input" / (name + ".pdf")) != meta["pages"][name]:
            raise ValueError("Source changed")
        first, last = name.split("-")
        kind = "single" if first == last else "mixed"
        layout = json.loads((args.output / (name + ".layout.json")).read_text(encoding="utf8"))
        for i, seen in enumerate(observed(layout, first, last)):
            lang = first if i < SWITCH else last
            part = "prefix" if i < SWITCH else "suffix"
            ref = meta["labels"][lang][i]
            error = edits(ref, seen)
            for key in (f"{kind}_{part}", f"{kind}_{part}_{lang}"):
                s = sums.setdefault(key, dict(rows=0, exact=0, empty=0, chars=0, edits=0))
                s["rows"] += 1
                s["exact"] += int(error == 0)
                s["empty"] += int(not seen)
                s["chars"] += len(ref)
                s["edits"] += error
    for s in sums.values():
        s["cer"] = s["edits"] / s["chars"]
    print(json.dumps(dict(manifest_sha256=sha(meta_path), faded=meta["faded"], pages=len(outputs),
                          results=sums), indent=2, sort_keys=True))


def main():
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = cli.add_subparsers(dest="task", required=True)
    gen = sub.add_parser("make")
    gen.add_argument("root", type=Path)
    gen.add_argument("--font", type=Path, default=Path(DEFAULT_FONT))
    gen.add_argument("--faded", action="store_true")
    read = sub.add_parser("score")
    read.add_argument("root", type=Path)
    read.add_argument("output", type=Path)
    args = cli.parse_args()
    (make if args.task == "make" else score)(args)


if __name__ == "__main__":
    main()
