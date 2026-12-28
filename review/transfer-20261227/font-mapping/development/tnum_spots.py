"""Evaluate hand-transcribed numeric spots in four development PDF layouts.

Run python3 tnum_spots.py OUTPUT_DIRECTORY. Requires one .layout.json with
--words per source. These manually selected spots are development diagnostics.
They do not estimate generalization. No document content is sent anywhere.
"""
import argparse
from collections import Counter
import json
from pathlib import Path
import re


# Scotiabank Q3 2024. Poppler -scale-to 1750, 1353 x 1750, top-left origin.
# Each row specifies top and bottom followed by a sequence of reference cells
# (left, right, printed string). Selection uses the rendering, before scoring.
SD = (
    (394, 414, (884, 971, "20.9906"), (1037, 1130, "8.21370")),
    (414, 434, (884, 971, "12.25"), (1037, 1130, "4.900")),
    (434, 454, (884, 971, "9.25"), (1037, 1130, "3.700")),
    (454, 474, (884, 971, "9.0625"), (1037, 1130, "3.625")),
    (474, 494, (884, 971, "17.5575"), (1037, 1130, "7.023")),
    (494, 514, (884, 971, "21.5625"), (1037, 1130, "8.625")),
    (514, 534, (884, 971, "20.0000"), (1037, 1130, "8.000")),
    (596, 616, (1180, 1257, "4.500")),
    (616, 636, (1180, 1257, "2.836")),
)
TT = (
    (409, 432, (526, 611, "41,735"), (663, 748, "37,754"), (799, 868, "3,981"),
     (988, 1065, "127"), (1191, 1257, "(867)")),
    (432, 454, (526, 611, "38,446"), (663, 748, "32,987"), (799, 868, "5,459"),
     (988, 1065, "(474)"), (1191, 1257, "(994)")),
    (454, 477, (526, 611, "33,460"), (663, 748, "28,893"), (799, 868, "4,567"),
     (988, 1065, "(1,848)"), (1191, 1257, "(48)")),
    (930, 950, (545, 640, "58,329")),
)
LAON = (
    (269, 286, (689, 743, "259"), (757, 819, "349"), (836, 895, "580"),
     (910, 969, "1,188")),
    (301, 317, (689, 743, "(86)"), (757, 819, "89"), (836, 895, "83"),
     (910, 969, "86")),
    (333, 349, (689, 743, "(3)"), (757, 819, "(6)"), (910, 969, "(9)")),
    (349, 365, (689, 743, "(22)"), (757, 819, "3"), (910, 969, "(19)")),
    (381, 397, (757, 819, "(44)"), (836, 895, "(15)")),
)
DOTTED = (
    (343, 363, (1001, 1148, "16")),
    (377, 397, (1001, 1148, "75-79")),
    (411, 430, (1001, 1148, "81-82, 86-93")),
    (446, 464, (710, 805, "51-55")),
    (472, 491, (1001, 1148, "73-75")),
    (505, 525, (1001, 1148, "75-79")),
    (539, 559, (1001, 1148, "80")),
    (573, 593, (1001, 1148, "76-77")),
    (616, 634, (710, 805, "51-53"), (811, 993, "4-5"), (1001, 1148, "56-59"),
     (1155, 1257, "210")),
    (634, 652, (710, 805, "51-52, 82"), (811, 993, "22-24"), (1001, 1148, "60")),
    (667, 686, (811, 993, "19-20")),
)
PAGES = {
    "sd-2026-08-13_page1": SD,
    "tt-2026-08-11_page1": TT,
    "laon-2026-08-13_page1": LAON,
    "dotted-2026-08-13_page1": DOTTED,
}


def clean(s):
    """Ignore whitespace and a single leading dollar sign. Preserve punctuation."""
    return re.sub(r"\s+", "", s).removeprefix("$")


def score(page, reference, detail=False):
    words = []
    for w in page["words"]:
        if w.get("excluded") or w.get("hidden"):
            continue
        b = w["bbox"]
        x = (b["x"] + b["w"] / 2) * 1353 / page["width"]
        y = (b["y"] + b["h"] / 2) * 1750 / page["height"]
        words.append((x, y, w["text"]))
    counts = Counter()
    for top, bottom, *cells in reference:
        for left, right, expected in cells:
            group = sorted((x, s) for x, y, s in words
                           if left <= x < right and top <= y < bottom)
            actual = clean("".join(s for x, s in group))
            target = clean(expected)
            counts["spots"] += 1
            counts["exact"] += int(actual == target)
            counts["empty"] += int(not actual)
            if target.startswith("("):
                counts["negative"] += 1
                counts["negative_exact"] += int(actual == target)
            if detail:
                import sys
                print((left, top, right, bottom), repr(target), repr(actual), file=sys.stderr)
    return counts


def main(directory, detail):
    out = {}
    all_spots = Counter()
    amounts = Counter()
    for name, ref in PAGES.items():
        layout = json.loads((directory / (name + ".layout.json")).read_bytes())
        page, = layout["pages"]
        if not page.get("words"):
            raise ValueError(f"Missing --words for {name}")
        if Path(layout["summary"]["source"]).stem != name:
            raise ValueError(f"Wrong source for {name}")
        result = score(page, ref, detail)
        if result["spots"] != 16:
            raise ValueError("Unexpected annotation count")
        out[name] = result
        all_spots.update(result)
        if ref is not DOTTED:
            amounts.update(result)
    out.update(all_spots=all_spots, monetary_and_rate_cells=amounts)
    print(json.dumps(out, indent=2, sort_keys=True))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("--details", action="store_true")
    args = cli.parse_args()
    main(args.directory, args.details)
