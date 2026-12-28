"""Frozen transfer trial for native Type 1 amount recognition. See PROTOCOL.md."""

import argparse
import json
import sys
from hashlib import sha256
from pathlib import Path

import pymupdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_digits import trial  # noqa: E402

LOCK = "9ccb9686c44b4cf8dcf2c93a228f3afc9347052e69e5c1f8702bc14f0e832a05"
IDENTITY = "0123456789"
# Map printed digits to source character codes. Both endpoints retain the
# WinAnsi values so omitting them from Differences preserves their glyphs.
FACES = [
    ("Times-Bold", [48, 53, 51, 55, 56, 49, 52, 50, 54, 57], "0153426789"),
    ("Helvetica-Oblique", [48, 198, 192, 194, 197, 199, 193, 195, 196, 57], "0128456739"),
    ("Courier-Bold", [48, 81, 75, 85, 83, 66, 67, 78, 87, 57], "0123654789"),
]
# Flags, bounding box, italic angle, ascent, descent, cap height, stem width.
METRICS = {
    "Times-Bold": (34, "-168 -218 1000 935", 0, 683, -217, 676, 139),
    "Helvetica-Oblique": (96, "-170 -225 1116 931", -12, 718, -207, 718, 88),
    "Courier-Bold": (33, "-113 -250 749 801", 0, 629, -157, 562, 106),
}
STUBS = ["Harbor", "Quarry", "Ridge", "Orchard", "Cedar", "Summit", "Lakeside", "Grove"]


def rows(index):
    yield ["Branch", "Budget", "Revision", "Revised"]
    for i, label in enumerate(STUBS):
        budget = 431827 + (i * 928531 + index * 641873) % 7400013
        diff = 907 + (i * 18373 + index * 41123) % 213741
        if i % 2:
            diff = -diff
        revision = f"({-diff / 100:,.2f})" if i % 4 == 3 else f"{diff / 100:,.2f}"
        yield [label, f"{budget / 100:,.2f}", revision, f"{(budget + diff) / 100:,.2f}"]


def metadata(pdf, face, codes, descriptor, widths, control):
    if control:
        marker = b"/ToUnicode 7 0 R"
        if pdf.count(marker) != 1:
            raise ValueError("Missing Unicode reference")
        pdf = pdf.replace(marker, b" " * len(marker))  # Keep the original xref offsets.
    with pymupdf.open(stream=pdf, filetype="pdf") as doc:
        font = doc[0].get_fonts()
        (ref,) = [f[0] for f in font if f[4] == "A" and f[3] == face]
        if descriptor:
            flags, box, angle, asc, desc, cap, stem = METRICS[face]
            obj = doc.get_new_xref()
            doc.update_object(
                obj,
                f"<< /Type /FontDescriptor /FontName /{face} /Flags {flags} "
                f"/FontBBox [{box}] /ItalicAngle {angle} /Ascent {asc} /Descent {desc} "
                f"/CapHeight {cap} /StemV {stem} >>",
            )
            doc.xref_set_key(ref, "FontDescriptor", f"{obj} 0 R")
        if widths:
            metrics = pymupdf.Font(fontname=face)
            glyphs = {code: str(i) for i, code in enumerate(codes)}
            advances = []
            for code in range(40, max(codes) + 1):
                glyph = glyphs.get(code, bytes([code]).decode("cp1252", errors="replace"))
                advances.append(str(round(metrics.glyph_advance(ord(glyph)) * 1000)))
            doc.xref_set_key(ref, "FirstChar", "40")
            doc.xref_set_key(ref, "LastChar", str(max(codes)))
            doc.xref_set_key(ref, "Widths", "[" + " ".join(advances) + "]")
        return doc.tobytes(garbage=1, no_new_id=True)


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    key = {}
    for i, (face, codes, swap) in enumerate(FACES):
        grid = list(rows(i))
        # Configure the original writer for a new grid, font and digit exchange.
        trial.X = [28, 142 + i * 8, 301, 452 - i * 6, 593]
        trial.Y = [24 + i * 4 + j * (30 - i) for j in range(len(grid) + 1)]
        reference = trial.raster(trial.make_pdf(grid, face, None, None))
        for kind in ("full", "partial", "control"):
            widths = (i + int(kind == "partial")) % 2 == 0
            modes = ["absent"] if kind == "control" else ["clean", "swap"]
            for mode in modes:
                digits = swap if mode == "swap" else IDENTITY
                tag = f"{kind}_{mode}"
                trial.VARIANTS[tag] = digits
                base = trial.make_pdf(grid, face, codes, tag)
                for descriptor in (False, True):
                    variant = tag + ("_described" if descriptor else "_bare")
                    name = f"revision-{i}-{variant}"
                    pdf = metadata(base, face, codes, descriptor, widths, kind == "control")
                    if trial.raster(pdf) != reference:
                        raise ValueError(f"Glyphs changed in {name}")
                    (folder / f"{name}.pdf").write_bytes(pdf)
                    key[name] = dict(
                        variant=variant,
                        face=face,
                        widths=widths,
                        digits=digits,
                        grid=grid,
                        x=trial.X,
                        y=trial.Y,
                        source=blake3(pdf).hexdigest(),
                        raster=sha256(reference).hexdigest(),
                    )
    (root / "key.json").write_text(json.dumps(key, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--layouts", type=Path)
    args = parser.parse_args()
    trial.LOCK = LOCK
    trial.generate = generate
    trial.run(args.root, args.layouts)
