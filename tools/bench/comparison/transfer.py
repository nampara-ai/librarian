#!/usr/bin/env python3
"""Independent OCR transfer control using five published UDHR translations.

Generate with Python 3, Pillow (RAQM), PyMuPDF and Debian Noto fonts:
    python3 transfer.py make TRIAL   # fresh TRIAL/input, sources in TRIAL/source
    # Run Librarian on TRIAL/input with --words --ocr=selective
    python3 transfer.py score TRIAL OUTPUT_DIR > aggregate.json

Sources: Office of the High Commissioner for Human Rights, https://www.ohchr.org/
and the Aalto UDHR collection, https://research.ics.aalto.fi/cog/data/udhr/.
Vatanen, Väyrynen and Virpioja (2010), Language identification of short text
segments with n-gram models, LREC. Unicode text supplied by Titus Wormer's udhr
6.0.0, https://github.com/wooorm/udhr. Keep source texts and OCR private.

Five archive cases use image crops and a complete rasterized Korean page.
References for the four crops are visually matched published text (silver).
Korean text must match the manually checked Aalto transcript without whitespace.
Ten generated scans cross the same five prefix panels with the same five tails:
each panel appears once in a single-script page and once in a mixed-script page.
The position of the script change varies relative to the 48-region OCR batch.
NFC character error excludes spaces and treats each insertion, deletion and
substitution equally. Score archive Markdown and fixed-row OCR words separately.
"""
import argparse
import hashlib
import json
import os
import ssl
import tarfile
import unicodedata
from html.parser import HTMLParser
from io import BytesIO
from pathlib import Path
from urllib.request import urlopen

AALTO = "https://research.ics.aalto.fi/cog/data/udhr/"
NPM = "https://registry.npmjs.org/udhr/-/udhr-6.0.0.tgz"
SOURCES = {
    NPM: "132b50c2d16a68d485289b81aab9e04855af0795463d9bcd471ab47024181c9d",
    AALTO+"pdf/hnd.pdf": "317e976c158f8d538fbe394746e52488b847f48f42c1af81780835fccc462f86",
    AALTO+"pdf/kkn.pdf": "99fe0be5b551f2e190486ceb6ed63224064156da17bd8635b83304707e18ba3b",
    AALTO+"pdf/tcv.pdf": "6496dff2522c1d003d24e7ecbd01aa80dc8f1d89fab6d7123a3ff03c36d29b1e",
    AALTO+"pdf/tcw.pdf": "4c8278a11d4368fcb60995c9512ca9716b8430570ab36e16c672cd5558966c67",
    AALTO+"pdf/thj.pdf": "100b93699314e461e55e9dfe5fbe2eabdc70ce00d5cde314bef6a79d0e84c084",
    AALTO+"txt/kkn.txt": "b9c4b2093e8ecc9cad3bbf6fe56c0cc2725c4d1343c83ceff38e81526cb1fb6d",
}
# Language, Aalto file, one-based page, 82 dpi crop edges, last text node,
# font family, prefix rows, suffix rows, left edge, available width in pixels.
CASES = {
    "hin": ("hnd", 3, (119, 82, 572, 216), 2, "Devanagari", 46, 12, 130, 970),
    "tam": ("tcv", 1, (93, 130, 581, 222), 1, "Tamil", 51, 10, 365, 1210),
    "tel": ("tcw", 1, (92, 145, 308, 238), 2, "Telugu", 54, 13, 263, 1080),
    "tha": ("thj", 1, (90, 134, 578, 306), 3, "Thai", 49, 11, 180, 1110),
    "kor": ("kkn", 1, None, None, "CJK", 57, 9, 560, 950),
}
W, H, CUT = 1776, 3612, 2756


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def compact(s):
    return "".join(unicodedata.normalize("NFC", s).split())


def acquire(folder):
    folder.mkdir(exist_ok=True, parents=True)
    for url, checksum in SOURCES.items():
        path = folder / url.split("/")[-1]
        if not url.startswith("https://"):
            raise ValueError("Require an HTTPS source")
        if not path.exists():
            ctx = ssl.create_default_context(cafile=os.environ.get("SSL_CERT_FILE"))
            with urlopen(url, timeout=60, context=ctx) as r:  # noqa: S310 - Fixed HTTPS inputs with pinned SHA-256.
                data = r.read()
            if hashlib.sha256(data).hexdigest() != checksum:
                raise ValueError(f"Download changed: {url}")
            path.write_bytes(data)
        if digest(path) != checksum:
            raise ValueError(f"Source mismatch: {url}")


class Passages(HTMLParser):
    def __init__(self, raw):
        super().__init__()
        self.text = []
        self.feed(raw.decode("utf8"))
        self.close()

    def handle_data(self, data):
        if data.strip():
            self.text.append(" ".join(data.split()))


def archive(source, lang, text):
    import fitz
    from PIL import Image, ImageOps
    stem, number, crop, last = CASES[lang][:4]
    with fitz.open(source / (stem + ".pdf")) as doc:
        page = doc[number-1]
        if crop:
            ref = " ".join(text[1:last+1])
            rect = fitz.Rect([p * 72 / 82 for p in crop])
        else:
            ref = page.get_text()
            if not compact(ref) or not compact((source / "kkn.txt").read_text()).startswith(compact(ref)):
                raise ValueError("Korean transcript mismatch")
            rect = page.rect
        pm = page.get_pixmap(dpi=164, clip=rect, colorspace=fitz.csGRAY)
        image = Image.frombytes("L", (pm.width, pm.height), pm.samples)
    if crop:
        image = ImageOps.expand(image, 40, 255)
    return image, ref


def wrap(paragraphs, font, width):
    for text in paragraphs:
        # Thai font lacks these punctuation characters. Select whole passages.
        if set("[]") & set(text):
            continue
        line = ""
        for word in text.split():
            candidate = (line + " " + word).strip()
            if line and font.getlength(candidate) > width:
                yield line
                line = word
            else:
                line = candidate
        if line:
            yield line


def panels(lang, text, fontdir, fonts):
    from itertools import islice

    from PIL import Image, ImageDraw, ImageFont
    family, prefix, suffix, left, width = CASES[lang][4:]
    cjk = family == "CJK"
    result = []
    for tail, count in enumerate((prefix, suffix)):
        serif = (list(CASES).index(lang) + tail) % 2
        face = "Noto" + ("Serif" if serif else "Sans") + family + "-Regular"
        file = fontdir / ("opentype" if cjk else "truetype") / "noto" / (face + (".ttc" if cjk else ".ttf"))
        fonts[file.name] = digest(file)
        size = 34 if not tail else 39
        font = ImageFont.truetype(str(file), size, index=int(cjk))
        section = text[14:56] if not tail else text[66:]
        rows = list(islice(wrap(section, font, width), count))
        if len(rows) != count:
            raise ValueError(f"Insufficient {lang} material, have {len(rows)} of {count}")
        height = H - CUT if tail else CUT
        pitch = (height-105)//count
        inset = (height - count*pitch)//2
        image = Image.new("L", (W, height), 255)
        labels = []
        for i, row in enumerate(rows):
            x0,y0,x1,y1 = font.getbbox(row)
            strip = Image.new("L", (x1-x0,y1-y0), 255)
            ImageDraw.Draw(strip).text((-x0,-y0), row, font=font, fill=16)
            # Preserve entire unspaced runs on a line, including Thai.
            strip.thumbnail((width,pitch-6), Image.Resampling.LANCZOS)
            x = left + (width - strip.width if tail and i % 3 == 0 else 0)
            center = inset + pitch*i + pitch//2
            image.paste(strip, (x, center - strip.height//2))
            labels.append([center + CUT * tail, row])
        if not tail:
            image = image.resize((W//2, height//2), Image.Resampling.BOX).resize(
                (W,height), Image.Resampling.BILINEAR).point(lambda p: 63+p*192/255)
        result.append((image,labels))
    return result


def save(image, path, dpi):
    import fitz
    stream = BytesIO()
    image.save(stream, format="PNG")
    with fitz.open() as doc:
        page = doc.new_page(width=image.width*72/dpi, height=image.height*72/dpi)
        page.insert_image(page.rect, stream=stream.getvalue())
        doc.save(path, no_new_id=True, deflate=True)
    return digest(path)


def make(root, fontdir):
    import fitz
    import PIL
    from PIL import Image, features
    if not features.check("raqm"):
        raise RuntimeError("Require libraqm for complex-script shaping")
    source, dest = root / "source", root / "input"
    acquire(source)
    dest.mkdir()
    pages, parts, fonts = {}, {}, {}
    with tarfile.open(source / NPM.split("/")[-1]) as tf:
        for lang in CASES:
            raw = tf.extractfile("package/declaration/" + lang + ".html").read()
            text = Passages(raw).text
            image, ref = archive(source, lang, text)
            name = "archive-" + lang
            pages[name] = dict(kind="archive", ref=ref, sha256=save(image, dest/(name+".pdf"), 164))
            parts[lang] = panels(lang, text, fontdir, fonts)
    langs = list(CASES)
    for i, lang in enumerate(langs):
        for kind, first in [("single",lang), ("mixed",langs[i-1])]:
            top, upper = parts[first][0]
            bottom, lower = parts[lang][1]
            image = Image.new("L", (W,H), 255)
            image.paste(top)
            image.paste(bottom,(0,CUT))
            name = kind + "-" + lang
            pages[name] = dict(kind=kind, prefix=upper, suffix=lower, sha256=save(image,dest/(name+".pdf"),216))
    meta = dict(pages=pages, fonts=fonts, pillow=PIL.__version__, pymupdf=fitz.VersionBind, sources=SOURCES)
    (root/"manifest.json").write_text(json.dumps(meta, ensure_ascii=False),encoding="utf8")


def distance(a, b):
    if a == b:
        return 0
    row = list(range(len(b)+1))
    for i, x in enumerate(a):
        new = [i+1]
        for j, y in enumerate(b):
            new.append(min(new[-1]+1, row[j+1]+1, row[j]+(x!=y)))
        row = new
    return row[-1]


def tally(results, keys, expected, found):
    ref, obs = compact(expected), compact(found)
    n = distance(ref,obs)
    for key in keys:
        bucket = results.setdefault(key, dict(units=0, exact=0, empty=0, chars=0, edits=0))
        bucket["units"] += 1
        bucket["exact"] += int(n==0)
        bucket["empty"] += int(not obs)
        bucket["chars"] += len(ref)
        bucket["edits"] += n


def score(root, out):
    from bisect import bisect_right
    manifest = root / "manifest.json"
    meta = json.loads(manifest.read_text(encoding="utf8"))
    expected = {k+"-"+lang for lang in CASES for k in ("archive","mixed","single")}
    if set(meta["pages"]) != expected or meta["sources"] != SOURCES:
        raise ValueError("Wrong manifest")
    for ext in (".md",".layout.json"):
        if {p.name.removesuffix(ext) for p in out.glob("*"+ext)} != expected:
            raise ValueError("Missing or extra output files")
    totals = {}
    for name, truth in sorted(meta["pages"].items()):
        if digest(root/"input"/(name+".pdf")) != truth["sha256"]:
            raise ValueError("Changed scan")
        raw = json.loads((out/(name+".layout.json")).read_text(encoding="utf8"))
        doc = raw["document"]
        [page] = raw["pages"]
        [summary] = doc["pages"]
        stats = doc["stats"]
        if (stats["unassigned_words"] or stats["duplicated_words"] or
                stats["chars_in"] != stats["chars_out"] + stats["hyphens_removed"] or
                summary["words"] != len(page["words"])):
            raise ValueError("Word accounting mismatch")
        kind = truth["kind"]
        if kind == "archive":
            md = (out/(name+".md")).read_text(encoding="utf8")
            tally(totals, ["archive_markdown"],truth["ref"],md)
            continue
        rows = truth["prefix"] + truth["suffix"]
        bounds = [(a[0]+b[0])/2 for a,b in zip(rows,rows[1:], strict=False)]
        values = [[] for _ in rows]
        for word in page["words"]:
            if word.get("excluded") is not None:
                continue
            r = word["bbox"]
            y = (r["y"] + r["h"]/2)*H/summary["height"]
            values[bisect_right(bounds,y)].append((r["x"]+r["w"]/2, word["text"]))
        for j, ((_,ref), words) in enumerate(zip(rows,values,strict=True)):
            area = "prefix" if j < len(truth["prefix"]) else "suffix"
            words.sort(key=lambda item:item[0])
            obs = "".join(text for _,text in words)
            tally(totals,[kind+"_"+area, "rendered_"+area],ref,obs)
    for v in totals.values():
        v["cer_excluding_whitespace"] = v["edits"]/v["chars"]
    report = dict(pages=len(expected), archive_units="pages", rendered_units="rows",
                  manifest_sha256=digest(manifest), sources=SOURCES, fonts=meta["fonts"],
                  pillow=meta["pillow"], pymupdf=meta["pymupdf"], results=totals)
    print(json.dumps(report,indent=2,sort_keys=True))


def main():
    cli = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = cli.add_subparsers(dest="task",required=True)
    gen = sub.add_parser("make")
    gen.add_argument("root",type=Path)
    gen.add_argument("--fonts",type=Path,default=Path("/usr/share/fonts"))
    calc = sub.add_parser("score")
    calc.add_argument("root",type=Path)
    calc.add_argument("output",type=Path)
    args = cli.parse_args()
    if args.task == "make":
        make(args.root, args.fonts)
    else:
        score(args.root, args.output)


if __name__ == "__main__":
    main()
