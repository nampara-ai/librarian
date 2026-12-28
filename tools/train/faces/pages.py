"""Write pages with bold and italic words as HTML, for print.mjs.

usage: pages.py FONTS TEXT... --out FOLDER --pages N --seed S [--keep PART]

FONTS holds a folder for each family of Fontsource, as fonts.py fetches them.
TEXT are Markdown files; their sentences are mixed, and names, dates and amounts
are made up. The families are divided by the SHA-256 of their name: one in five
is kept for the check (`--keep check`) and never used for training.
"""
import argparse
import hashlib
import html
import random
import re
from pathlib import Path

STYLES = ("400-normal", "400-italic", "700-normal", "700-italic")
# Families that have the look or the widths of the types of most office documents.
USUAL = set("arimo tinos cousine carlito caladea eb-garamond libre-baskerville stix-two-text libertinus-serif source-serif-4 "
            "source-sans-3 pt-serif pt-sans open-sans lato roboto noto-serif noto-sans ibm-plex-sans fira-sans gelasio".split())
ACCENTS = {"a": "áàâäãå", "c": "çç", "e": "éèêë", "i": "íìîï", "n": "ñ", "o": "óòôöõø", "u": "úùûü", "y": "ýÿ"}
SYLLABLES = "ba be bo da de di fa ga ha ka ko la le lo ma me mo na ne no pa pe ra re ri ro sa se so ta te ti to va ve wa".split()


def families(folder, keep):
    found = []
    for path in sorted(folder.iterdir()):
        files = {style: sorted(path.glob(f"*-latin-{style}.woff*")) for style in STYLES}
        held = hashlib.sha256(path.name.encode()).digest()[0] % 5 == 0
        if all(files.values()) and held == (keep == "check"):
            found.append((path.name, {style: f[0] for style, f in files.items()}))
    return found


def sentences(files):
    text = "\n".join(Path(f).read_text(encoding="utf-8") for f in files)
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    text = re.sub(r"^(?:\||#).*$", "", text, flags=re.M)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)|[*`_]", lambda m: m.group(1) or "", text)
    found = [" ".join(s.split()) for s in re.split(r"(?<=[.!?])\s+", text)]
    return [s for s in found if 4 <= len(s.split()) <= 40 and s.isascii()]


class Page:
    def __init__(self, draw, families, pool):
        self.draw, self.pool = draw, pool
        weights = [4 if name in USUAL else 1 for name, _ in families]
        self.body, self.other = draw.choices(families, weights, k=2)
        if draw.random() < 0.6:
            self.other = self.body
        self.size = draw.choice([7.5, 8, 8.5, 9, 9.5, 10, 10, 10.5, 11, 11, 12, 13])
        self.columns = draw.choice([1, 1, 1, 2, 2, 3])
        self.often = draw.choice([0, 0.01, 0.02, 0.04, 0.08])
        self.accents = draw.choice([0, 0, 0.05, 0.15])
        # A page of a form or a list is made of short pieces and has little running text.
        self.kind = draw.choices(["text", "form", "list"], [6, 2, 2])[0]
        if self.kind != "text":
            self.columns = draw.choice([1, 1, 1, 2])

    def name(self):
        parts = self.draw.choices(SYLLABLES, k=self.draw.choice([2, 2, 3]))
        return "".join(parts).capitalize()

    def amount(self):
        value = self.draw.choice([self.draw.randrange(1, 999), self.draw.randrange(1000, 9_999_999)])
        text = f"{value:,}" + (f".{self.draw.randrange(100):02}" if self.draw.random() < 0.4 else "")
        return self.draw.choice([text, text, "$" + text, f"({text})", f"{value % 100}%"])

    def small(self):
        """A rank, a mark, a date, a time or a code, as lists hold them."""
        draw = self.draw
        return draw.choice([str(draw.randrange(10)), str(draw.randrange(10)), str(draw.randrange(100)), "-",
                            f"{draw.randrange(1, 29):02}/{draw.randrange(1, 13):02}/{draw.randrange(1990, 2027)}",
                            f"{draw.randrange(24):02}:{draw.randrange(60):02}", str(draw.randrange(10_000, 99_999)),
                            "".join(draw.choices("ABCDEFGHKLMNPRSTUV", k=3)), f"{draw.randrange(10)},{draw.randrange(100):02}"])

    def accented(self, text):
        if not self.accents:
            return text
        return "".join(self.draw.choice(ACCENTS[c]) if c in ACCENTS and self.draw.random() < self.accents else c for c in text)

    def words(self):
        words = self.draw.choice(self.pool).split()
        for at in range(len(words)):
            if self.draw.random() < 0.05:
                words[at] = self.draw.choice([self.name, self.amount, self.small])()
        return [self.accented(word) for word in words]

    def short(self, most=4):
        text = " ".join(self.words()[: self.draw.randrange(1, most + 1)]).rstrip(".,;:")
        return text.upper() if self.draw.random() < 0.25 else text

    def runs(self, words):
        """Mark runs of words as bold, italic or both."""
        out, at, draw = [], 0, self.draw
        while at < len(words):
            if draw.random() < self.often:
                count = min(draw.choice([1, 1, 2, 3, 4, 6, 9]), len(words) - at)
                tag = draw.choice(["b", "b", "i", "i", "bi"])
                run = " ".join(html.escape(w) for w in words[at : at + count])
                if draw.random() < 0.2:
                    run = f"<span style='text-transform:uppercase'>{run}</span>"
                if draw.random() < 0.15:
                    run = f"<u>{run}</u>"
                out.append("".join(f"<{t}>" for t in tag) + run + "".join(f"</{t}>" for t in reversed(tag)))
                at += count
            else:
                out.append(html.escape(words[at]))
                at += 1
        return " ".join(out)

    def face(self, bold=0.5, italic=0.15):
        bold, italic = self.draw.random() < bold, self.draw.random() < italic
        return f"font-weight:{700 if bold else 400};font-style:{'italic' if italic else 'normal'};"

    def heading(self):
        words = self.words()[: self.draw.randrange(1, 9)]
        style = self.draw.choice(["none", "none", "uppercase", "capitalize"])
        size = self.size * self.draw.choice([1, 1, 1.1, 1.2, 1.4, 1.7, 2.2])
        dark = self.draw.random() < 0.12
        shade = "background:#234;color:#fff;padding:3pt 5pt;" if dark else self.draw.choice(
            ["", "", "", "", "text-decoration:underline;", "border:0.7pt solid #000;padding:2pt 4pt;", "background:#ddd;padding:2pt 4pt;",
             "border-bottom:0.7pt solid #000;", "text-align:center;"])
        return (f"<div style=\"font-family:'{self.other[0]}';font-size:{size:.1f}pt;text-transform:{style};{shade}"
                f"margin:7pt 0 3pt;{self.face(0.75, 0.15)}\">{html.escape(' '.join(words).rstrip('.'))}</div>")

    def paragraph(self):
        words = [w for _ in range(self.draw.randrange(1, 5)) for w in self.words()]
        style = self.face(0.06, 0.06)
        label = f"<b>{html.escape(' '.join(self.words()[:2]).rstrip('.,'))}:</b> " if self.draw.random() < 0.15 else ""
        return f"<p style='margin:0 0 5pt;{style}'>{label}{self.runs(words)}</p>"

    def list(self):
        items = "".join(f"<li>{self.runs(self.words())}</li>" for _ in range(self.draw.randrange(2, 6)))
        return f"<ul style='margin:0 0 5pt;padding-left:14pt'>{items}</ul>"

    def fields(self):
        """Labels with their values, one pair or two in a line."""
        draw, rows = self.draw, []
        label, value = self.face(0.7, 0.05), self.face(0.12, 0.05)
        mark, wide = draw.choice([":", "", " :"]), draw.choice([28, 34, 42])
        pairs = draw.choice([1, 1, 2]) if self.columns == 1 else 1
        line = draw.choice(["", "", "border-bottom:0.5pt solid #666;", "border:0.5pt solid #000;"])
        for _ in range(draw.randrange(3, 10)):
            cells = ""
            for _ in range(pairs):
                said = draw.choice([self.small, self.amount, self.name, self.short, lambda: "." * draw.randrange(10, 40), lambda: ""])()
                cells += (f"<td style='width:{wide // pairs}%;padding:1.5pt 4pt;{line}{label}'>{html.escape(self.short())}{mark}</td>"
                          f"<td style='padding:1.5pt 4pt;{line}{value}'>{html.escape(said)}</td>")
            rows.append(f"<tr>{cells}</tr>")
        return f"<table style='width:100%;border-collapse:collapse;margin:3pt 0 7pt'>{''.join(rows)}</table>"

    def grid(self):
        """A long list: a number, one or two names and many small values."""
        draw = self.draw
        count = {1: draw.randrange(4, 10), 2: draw.randrange(3, 5), 3: 2}[self.columns]
        kinds = [self.small if draw.random() < 0.7 else self.amount if draw.random() < 0.4 else lambda: self.short(2) for _ in range(count)]
        line = draw.choice(["", "border:0.5pt solid #000;", "border:0.5pt solid #000;", "border-bottom:0.4pt solid #999;"])
        head, body, first, last = self.face(0.8, 0.05), self.face(0.05, 0.04), self.face(0.25, 0.05), self.face(0.4, 0.05)
        shade, sides, rows = draw.choice(["", "", "background:#ddd;"]), [draw.choice(["left", "center", "right"]) for _ in kinds], []
        for row in range(draw.randrange(8, 34 if self.kind == "list" else 14)):
            texts = [self.short(2) if row == 0 else str(row) if at == 0 else kind() for at, kind in enumerate(kinds)]
            group = row and draw.random() < 0.06
            if group:
                rows.append(f"<tr><td colspan={count} style='padding:1.2pt 3pt;{line}{head}'>{html.escape(self.short())}</td></tr>")
            faces = [head if row == 0 else first if at == 0 else last if at == count - 1 else body for at in range(count)]
            cells = "".join(f"<td style='padding:1.2pt 3pt;text-align:{side};{line}{face}'>{html.escape(text)}</td>"
                            for side, face, text in zip(sides, faces, texts))
            rows.append(f"<tr style='{shade if row == 0 else ''}'>{cells}</tr>")
        return f"<table style='border-collapse:collapse;margin:4pt 0 7pt;font-size:{draw.choice([0.8, 0.9, 1])}em'>{''.join(rows)}</table>"

    def table(self):
        draw, columns = self.draw, self.draw.randrange(2, {1: 6, 2: 4, 3: 3}[self.columns])
        rows = []
        faces = [self.face(0.85, 0.05), self.face(0.04, 0.04), self.face(0.7, 0.05)]
        count = draw.randrange(3, 12)
        for row in range(count):
            face = faces[0 if row == 0 else 2 if row == count - 1 else 1]
            first = " ".join(self.words()[: draw.randrange(1, 5)]).rstrip(".,")
            cells = [first] + [self.name() if row == 0 else self.amount() for _ in range(columns - 1)]
            tds = "".join(f"<td style='text-align:{'left' if k == 0 else 'right'};padding:1.5pt 5pt'>{html.escape(c)}</td>"
                          for k, c in enumerate(cells))
            rows.append(f"<tr style='{face}'>{tds}</tr>")
        border = draw.choice(["", "border:0.5pt solid #000;", "border-bottom:0.5pt solid #888;"])
        return f"<table style='border-collapse:collapse;margin:4pt 0 7pt;font-size:0.95em'><style scoped>td{{{border}}}</style>{''.join(rows)}</table>"

    def html(self):
        draw = self.draw
        faces = "".join(
            f"@font-face{{font-family:'{name}';src:url('file://{path.resolve()}');font-weight:{style[:3]};font-style:{style[4:]}}}"
            for name, files in {self.body[0]: self.body[1], self.other[0]: self.other[1]}.items()
            for style, path in files.items())
        parts = [self.heading()]
        for _ in range(16):
            weights = {"text": [6, 2, 1, 1, 0.5, 0.5], "form": [1, 2, 0.5, 0.5, 5, 0.5], "list": [1, 1.5, 0, 0.5, 0.5, 4]}[self.kind]
            parts.append(draw.choices([self.paragraph, self.heading, self.list, self.table, self.fields, self.grid], weights)[0]())
        color = draw.choice(["#000", "#000", "#000", "#222", "#444", "#013"])
        return (f"<!doctype html><meta charset=utf-8><style>{faces}*{{font-synthesis:none}}body{{margin:0;width:612pt;height:560pt;"
                f"overflow:hidden;background:#fff;color:{color};font-family:'{self.body[0]}';font-size:{self.size}pt;"
                f"line-height:{draw.choice([1.1, 1.2, 1.3, 1.5])}}}#p{{padding:36pt 44pt;column-count:{self.columns};column-gap:18pt;"
                f"text-align:{draw.choice(['left', 'justify'])}}}</style><div id=p>{''.join(parts)}</div>")


def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("fonts", type=Path)
    options.add_argument("text", nargs="+")
    options.add_argument("--out", type=Path, required=True)
    options.add_argument("--pages", type=int, required=True)
    options.add_argument("--seed", type=int, required=True)
    options.add_argument("--keep", choices=["train", "check"], default="train")
    options = options.parse_args()
    found, pool = families(options.fonts, options.keep), sentences(options.text)
    options.out.mkdir(parents=True, exist_ok=True)
    for number in range(options.pages):
        draw = random.Random(f"{options.seed}/{number}")
        (options.out / f"s{options.seed}-{number:04}.html").write_text(Page(draw, found, pool).html(), encoding="utf-8")
    print(f"{options.pages} pages from {len(found)} families and {len(pool)} sentences")


if __name__ == "__main__":
    main()
