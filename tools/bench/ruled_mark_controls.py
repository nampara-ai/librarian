"""Run synthetic mark controls through the compiled ruled_review example.

Supply a new output folder. These PNGs have controlled first-pass word
positions. The Rust example performs grid detection and both OCR paths.
"""

import argparse
import json
import os
import subprocess
from functools import lru_cache
from pathlib import Path

from blake3 import blake3
from PIL import Image, ImageDraw, ImageFont

SHAPES = ("raised", "small", "ordinary", "neighbors")
PRIORS = ("absent", "low", "confident", "separate")
SUFFIXES = (12, 15, 17, 24, 35, 43, 52, 76)


@lru_cache(maxsize=64)
def glyph(path, ch, size):
    mask = Image.new("L", (60, 56), 255)
    ImageDraw.Draw(mask).text((4, 3), ch, font=ImageFont.truetype(path, size), fill=0)
    bounds = mask.point(lambda gray: 255 if gray < 155 else 0).getbbox()
    return mask.crop(bounds)


def word(text, x, y, w, h, line, confidence):
    return dict(
        text=text,
        bbox=dict(x=x, y=y, w=w, h=h),
        size=h,
        line=line,
        font=0,
        baseline=y + h,
        hyphen=False,
        origin="ocr",
        confidence=confidence,
    )


def fixture(font, case, prior, shade):
    image = Image.new("L", (1500, 680), 255)
    pen = ImageDraw.Draw(image)
    for x in range(30, 1471, 180):
        pen.line((x, 0, x, 679), fill=0)
    words = []
    # 64 candidates, in a fixed OCR queue. 32 high-confidence cells
    # supply the anchors and same-page digit examples.
    first = 0 if case in SHAPES else 20
    for i in range(96):
        j = i - first
        x, y = 68 + i % 8 * 180, 40 + i // 8 * 54
        trial = 0 <= j < 64
        if trial:
            text = str(100 * (1 + j // 8) + SUFFIXES[j % 8])
        else:
            text = f"{(2 * (i % 8) + i // 8) % 10}{7 * i % 10}{i % 10}"
        raised = (
            trial
            and case in SHAPES
            and ((j == 40 and case in ("raised", "neighbors")) or (j != 40 and case != "neighbors"))
        )
        small = raised or (case == "small" and j == 40)
        faces = [glyph(font, ch, 23 if small and k == 0 else 30) for k, ch in enumerate(text)]
        u = x
        top = y
        for k, face in enumerate(faces):
            t = y - face.height - (12 if k == 0 and raised else 0)
            top = min(top, t)
            image.paste(face, (u, t))
            u += face.width + 4
        end = u - 4
        if not trial:
            words.append(word(text, x, top, end - x, y - top, len(words), 0.97))
            continue
        if case == "dot":
            pen.rectangle((x - 7, y - 3, x - 5, y - 1), shade)
        elif case in ("inside", "core"):
            q = x + faces[0].width
            pen.rectangle((q + 1, y - 3, q + 2, y - 1), shade)
            if case == "core":
                pen.point((q + 1, y - 2), 154)
        elif case == "minus":
            pen.rectangle((x - 15, y - 10, x - 5, y - 9), shade)
        elif case == "dust":
            pen.point((x - 6, y - 7), shade)
        elif case == "rule":
            pen.line((x - 10, top - 1, x - 10, y), shade, width=2)
        if j == 40 and prior != "absent":
            if prior == "separate":
                words.append(
                    word(
                        "6",
                        x,
                        y - faces[0].height - (12 if raised else 0),
                        faces[0].width,
                        faces[0].height,
                        len(words),
                        0.95,
                    )
                )
            start = x + faces[0].width + 4
            words.append(
                word(
                    "12",
                    start,
                    y - 22,
                    end - start,
                    22,
                    len(words),
                    0.95 if prior == "confident" else 0.41,
                )
            )
        elif j > 40:
            words.append(word("9", x, top, end - x, y - top, len(words), 0.35))
    page = dict(
        number=1,
        width=image.width,
        height=image.height,
        words=words,
        images=[],
        raster_regions=[],
        rules=[],
        fills=[],
        drawings=[],
        links=[],
        text_chars=0,
        bad_chars=0,
    )
    return image, page, first


def exercise(reader, folder, font, case, prior, shade):
    image, page, first = fixture(font, case, prior, shade)
    base = folder / f"{case}-{prior}-{shade}"
    png = base.with_suffix(".png")
    image.save(png)
    digest = blake3(png.read_bytes()).hexdigest()
    layout = base.with_suffix(".layout.json")
    layout.write_text(json.dumps(dict(source_blake3=digest, pages=[page])))
    output = subprocess.check_output(
        [reader, png, layout, "eng"], env={**os.environ, "OMP_THREAD_LIMIT": "1"}, timeout=120
    )
    base.with_suffix(".json").write_bytes(output)
    result = json.loads(output)
    cells = result["cells"]
    selected = [i for i, c in enumerate(cells) if c["attempted"]]
    if len(cells) != 96 or selected != list(range(first, first + 64)):
        raise ValueError(f"unexpected grid or selected cells for {base}")
    for i in selected:
        if (cells[i]["row"], cells[i]["col"]) != divmod(i, 8):
            raise ValueError("unexpected grid address")
    target = first + 40
    cell = cells[target]
    matches = {m["cell"]: m for m in result["page_matches"]}
    return dict(
        case=case,
        prior=prior,
        shade=shade,
        proposals=sum(c["proposal"] is not None for c in cells),
        previews=sum("text" in m for m in matches.values()),
        warnings=sum("warning" in cells[i] for i in selected),
        target=dict(
            readings=cell["readings"],
            proposal=cell["proposal"],
            match=matches.get(target),
            warning=cell.get("warning"),
        ),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reader", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--font", default="DejaVuSans.ttf")
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    cases = [(shape, prior, 0) for shape in SHAPES for prior in PRIORS]
    cases.extend(
        (case, "absent", v)
        for case in ("dot", "inside", "minus", "dust", "rule")
        for v in (154, 155, 185, 210)
    )
    cases.append(("core", "absent", 185))
    for spec in cases:
        print(json.dumps(exercise(args.reader.resolve(), args.out, args.font, *spec)), flush=True)


if __name__ == "__main__":
    main()
