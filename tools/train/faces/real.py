"""Print pages of PDF files whose fonts are known, as a check on real documents.

usage: real.py PDF_FOLDER LAYOUT_FOLDER --out FOLDER --pages N

LAYOUT_FOLDER was written by `librarian parse PDF_FOLDER --words --ocr=off`. Of
each file the first page with real text and at least 15 bold or italic words is
taken. PAGE.png and PAGE.json are written as print.mjs writes them. These pages
are for the check only.
"""
import argparse
import json
from pathlib import Path

import pypdfium2


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("pdfs", type=Path)
    options.add_argument("layouts", type=Path)
    options.add_argument("--out", type=Path, required=True)
    options.add_argument("--pages", type=int, required=True)
    options = options.parse_args()
    options.out.mkdir(parents=True, exist_ok=True)
    done = 0
    for path in sorted(options.layouts.glob("*.layout.json")):
        if done == options.pages:
            break
        report, name = json.loads(path.read_text(encoding="utf-8")), path.name[:-12]
        fonts, source = report["fonts"], options.pdfs / f"{name}.pdf"
        for number, page in enumerate(report["pages"]):
            words = [w for w in page["words"] if w.get("origin", "native") == "native" and not w.get("excluded") and not w.get("rotated")]
            styled = [(int(fonts[w["font"]]["bold"]), int(fonts[w["font"]]["italic"])) for w in words]
            count = sum(b or i for b, i in styled)
            if not (100 <= len(words) <= 900 and 15 <= count <= len(words) * 0.6) or len(words) < len(page["words"]) * 0.9:
                continue
            pdf = pypdfium2.PdfDocument(source)
            pdf[number].render(scale=300 / 72, grayscale=True).to_pil().save(options.out / f"{name}.png")
            boxes = [[w["text"], *(round(w["bbox"][k], 2) for k in "xywh"), b, i] for w, (b, i) in zip(words, styled)]
            (options.out / f"{name}.json").write_text(json.dumps(boxes), encoding="utf-8")
            done += 1
            break
    print(done, "pages")


if __name__ == "__main__":
    main()
