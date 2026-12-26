#!/usr/bin/env python3
"""Typeset known paragraphs of right-to-left text as PDF files and score how
well a parser returns their words.

usage: typeset.py make --out DIR --texts FOLDER --fonts FOLDER [--seed N]
       typeset.py score --out DIR --librarian BIN [--pdfium LIB]

`--texts` holds the OPUS-100 files ar-en.parquet, en-fa.parquet, en-ur.parquet
and en-he.parquet; a missing file is skipped. `--fonts` holds unpacked
@fontsource packages, one folder per family. `make` needs pyarrow, Node with
Playwright, and LibreOffice for the files that end in -lo."""

import argparse
import base64
import collections
import difflib
import html
import json
import random
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

LANGUAGES = {
    "ar": ("ar-en", ["amiri", "noto-naskh-arabic", "cairo", "DejaVu Sans", "FreeSerif"]),
    "fa": ("en-fa", ["vazirmatn", "scheherazade-new", "DejaVu Sans"]),
    "ur": ("en-ur", ["noto-nastaliq-urdu", "noto-naskh-arabic", "DejaVu Sans"]),
    "he": ("en-he", ["frank-ruhl-libre", "heebo", "david-libre", "FreeSerif", "DejaVu Sans"]),
}
PRINT = """const {chromium}=require('playwright');const fs=require('fs');(async()=>{
const [folder,out]=process.argv.slice(2);const b=await chromium.launch();const p=await b.newPage();
for(const f of fs.readdirSync(folder).filter(f=>f.endsWith('.html'))){
await p.goto('file://'+folder+'/'+f);await p.evaluate(()=>document.fonts.ready);
await p.pdf({path:out+'/'+f.replace('.html','.pdf'),preferCSSPageSize:true});}await b.close()})()"""


def paragraphs(path, language, chance):
    import pyarrow.parquet

    rows = pyarrow.parquet.read_table(path).to_pylist()
    texts = [re.sub(r"\s+", " ", row["translation"][language]).strip() for row in rows]
    hidden = re.compile("[\ufb00-\ufeff\u200e\u200f\u202a-\u202e]")
    groups = [[], [], [], []]
    for text in texts:
        script = sum("\u0590" <= c <= "\u08ff" for c in text)
        if 30 < len(text) < 500 and script > 0.4 * len(text) and not hidden.search(text):
            kinds = (r"[A-Za-z]{3,}", r"[()\[\]«»]", r"\d", "")
            groups[next(i for i, kind in enumerate(kinds) if re.search(kind, text))].append(text)
    chosen = []
    for group, count in zip(groups, (25, 25, 25, 40), strict=True):
        chance.shuffle(group)
        chosen += group[:count]
    chance.shuffle(chosen)
    return chosen


def style(fonts, family, language):
    script = "hebrew" if language == "he" else "arabic"
    faces, names = "", []
    for subset in (script, "latin"):
        for file in sorted((fonts / family).glob(f"files/{family}-{subset}-400-normal.woff2")):
            data = base64.b64encode(file.read_bytes()).decode()
            names.append(f"'{family}-{subset}'")
            faces += f"@font-face{{font-family:{names[-1]};src:url(data:font/woff2;base64,{data})}}"
    return faces, ",".join(names) or f"'{family}'"


def make(args):
    chance = random.Random(args.seed)  # noqa: S311
    for name in ("pdf", "truth"):
        shutil.rmtree(args.out / name, ignore_errors=True)
        (args.out / name).mkdir(parents=True)
    with tempfile.TemporaryDirectory() as work:
        work = Path(work)
        for language, (pair, families) in LANGUAGES.items():
            source = args.texts / f"{pair}.parquet"
            if not source.exists():
                print(f"{source.name}: not found, skipped")
                continue
            texts = paragraphs(source, language, chance)
            for at, family in enumerate(families):
                name = f"{language}-{family.replace(' ', '').lower()}"
                own = texts[at * 20 : at * 20 + 24]
                faces, stack = style(args.fonts, family, language)
                align, size = "justify" if at % 2 else "right", 12 if at % 3 else 14
                body = "".join(f"<p>{html.escape(text)}</p>" for text in own)
                (work / f"{name}.html").write_text(
                    f"<!doctype html><html lang={language} dir=rtl><meta charset=utf-8><style>{faces}"
                    f"@page{{size:A4;margin:20mm}}body{{font:{size}px {stack};line-height:1.7;"
                    f"text-align:{align}}}p{{margin:0 0 9px}}</style><body>{body}"
                )
                (args.out / "truth" / f"{name}.txt").write_text("\n".join(own))
        (work / "print.js").write_text(PRINT)
        subprocess.run(["node", work / "print.js", work, args.out / "pdf"], check=True)
        for page in sorted(work.glob("*.html")):
            if page.stem.endswith(("dejavusans", "freeserif")):
                convert = ["soffice", "--headless", "--convert-to", "pdf:writer_web_pdf_Export"]
                subprocess.run([*convert, "--outdir", work, page], check=True, capture_output=True)
                shutil.move(work / f"{page.stem}.pdf", args.out / "pdf" / f"{page.stem}-lo.pdf")
                truth = args.out / "truth"
                shutil.copy(truth / f"{page.stem}.txt", truth / f"{page.stem}-lo.txt")
    print(json.dumps({"files": len(list((args.out / "pdf").glob("*.pdf")))}))


def compare(truth, found):
    size = max(1, len(truth) + len(found))
    shared = sum((collections.Counter(truth) & collections.Counter(found)).values())
    blocks = difflib.SequenceMatcher(None, truth, found, autojunk=False).get_matching_blocks()
    return 2 * shared / size, 2 * sum(block.size for block in blocks) / size


def score(args):
    scores = []
    with tempfile.TemporaryDirectory() as out:
        command = [args.librarian, "parse", args.out / "pdf", "--plain", "-o", out]
        command += ["--pdfium", args.pdfium] if args.pdfium else []
        subprocess.run(command, check=True, capture_output=True)
        for truth in sorted((args.out / "truth").glob("*.txt")):
            text = (Path(out) / f"{truth.stem}.md").read_text()
            text = re.sub(r"<br>|\\", "", re.sub(r"(?m)^(#+|-|>) ", "", text))
            scores.append(compare(truth.read_text().split(), text.split()))
            print(f"{truth.stem:32} words {scores[-1][0]:.4f} in order {scores[-1][1]:.4f}")
    words, order = (sum(part) / len(scores) for part in zip(*scores, strict=True))
    print(f"{'mean of ' + str(len(scores)) + ' files':32} words {words:.4f} in order {order:.4f}")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("action", choices=("make", "score"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--texts", type=Path)
    parser.add_argument("--fonts", type=Path)
    parser.add_argument("--seed", type=int, default=5)
    parser.add_argument("--librarian", type=Path)
    parser.add_argument("--pdfium", type=Path)
    args = parser.parse_args()
    args.out = args.out.resolve()
    needed = ("texts", "fonts") if args.action == "make" else ("librarian",)
    for name in needed:
        if getattr(args, name) is None:
            parser.error(f"{args.action} needs --{name}")
    (make if args.action == "make" else score)(args)


if __name__ == "__main__":
    main()
