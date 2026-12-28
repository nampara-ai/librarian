"""Matched partial WinAnsi digit names on Type 1 statements. See PROTOCOL.md."""

import argparse
import json
import sys
from hashlib import sha256
from pathlib import Path

import pymupdf
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from record_digits import trial  # noqa: E402

LOCK = "581cb103d8dc3bcd4a6e0cfa94b0d4df63e43d55dc80b372cc9cb50068ed2b87"
IDENTITY = "0123456789"
# Each tuple pairs the listed printed digits with their source codes, in order.
# The last field picks an exchange among the inherited codes.
DESIGNS = [
    ("Times-Italic", "29", (50, 57), "38"),
    ("Helvetica-Bold", "047", (215, 208, 212), "19"),
    ("Courier-Oblique", "5813", (56, 49, 51, 53), "27"),
    ("Times-BoldItalic", "63092", (202, 206, 203, 200, 201), "54"),
    ("Helvetica-BoldOblique", "740158", (48, 55, 52, 56, 49, 53), "96"),
    ("Courier-BoldOblique", "9482", (57, 52, 56, 50), "06"),
]
ROUTES = ["Aspen", "Birch", "Maple", "Elm", "Pine", "Oak", "Willow"]


def amount(cents, brackets=False):
    units, fraction = divmod(abs(cents), 100)
    text = f"{units:,}.{fraction:02d}"
    if cents >= 0:
        return text
    return f"({text})" if brackets else f"-{text}"


def rows(index):
    yield ["Route", "Fares", "Fees", "Refunds", "Net"]
    for i, label in enumerate(ROUTES):
        fares = 865219 + (i * 593029 + index * 833477) % 5500931
        fees = 1746 + (i * 17627 + index * 36181) % 195649
        refunds = 257 + (i * 32069 + index * 45337) % 103841
        yield [
            label,
            amount(fares),
            amount(-fees, i % 2 == 0),
            amount(-refunds, i % 2 == 1),
            amount(fares - fees - refunds),
        ]


def partial_pdf(grid, face, named, variant, swap):
    codes = [named.get(d, ord(d)) for d in IDENTITY]
    digits = IDENTITY.translate(str.maketrans(swap, swap[::-1]))
    trial.VARIANTS[variant] = digits
    base = trial.make_pdf(grid, face, codes, variant)
    by_code = sorted((code, d) for d, code in named.items())
    names = " ".join(f"{code} /{trial.DIGITS[int(d)]}" for code, d in by_code)
    encoding = f"<< /Type /Encoding /BaseEncoding /WinAnsiEncoding /Differences [{names}] >>"
    with pymupdf.open(stream=base, filetype="pdf") as doc:
        (ref,) = [f[0] for f in doc[0].get_fonts() if f[4] == "A" and f[3] == face]
        mapping = doc.xref_get_key(ref, "ToUnicode")[1]
        cmap = "" if variant == "absent" else f"/ToUnicode {mapping}"
        doc.update_object(
            ref,
            f"<< /Type /Font /Subtype /Type1 /BaseFont /{face} /Encoding {encoding} {cmap} >>",
        )
        pdf = doc.tobytes(garbage=1, no_new_id=True)
    if (b"/ToUnicode" in pdf) != (variant != "absent"):
        raise ValueError("Unexpected ToUnicode state")
    return pdf, digits


def generate(root):
    folder = root / "pdfs"
    folder.mkdir(parents=True)
    keys = {}
    for i, (face, explicit, codes, inherited) in enumerate(DESIGNS):
        named = dict(zip(explicit, codes, strict=True))
        if len({named.get(d, ord(d)) for d in IDENTITY}) != 10 or set(inherited) & named.keys():
            raise ValueError("Overlapping slots")
        grid = list(rows(i))
        trial.X = [23, 133 + i * 2, 246, 361, 474 - i, 596]
        trial.Y = [27 + i + j * (32 - i % 3) for j in range(len(grid) + 1)]
        reference = trial.raster(trial.make_pdf(grid, face, None, None))
        for variant, swap in [
            ("absent", ""),
            ("coherent", ""),
            ("explicit_swap", explicit[:2]),
            ("inherited_swap", inherited),
            ("cross_swap", explicit[-1] + inherited[1]),
        ]:
            name = f"fares-{i}-{variant}"
            pdf, digits = partial_pdf(grid, face, named, variant, swap)
            if trial.raster(pdf) != reference:
                raise ValueError(f"Glyphs changed in {name}")
            (folder / f"{name}.pdf").write_bytes(pdf)
            keys[name] = dict(
                variant=variant,
                face=face,
                named=named,
                digits=digits,
                grid=grid,
                x=trial.X,
                y=trial.Y,
                source=blake3(pdf).hexdigest(),
                raster=sha256(reference).hexdigest(),
            )
    (root / "key.json").write_text(json.dumps(keys, sort_keys=True, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--layouts", type=Path)
    args = parser.parse_args()
    trial.LOCK = LOCK
    trial.generate = generate
    trial.run(args.root, args.layouts)
