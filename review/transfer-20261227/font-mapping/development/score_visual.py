"""Audit retained source words and visible Markdown against the fixed visual spot check."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import unicodedata


def norm(s):
    return " ".join(unicodedata.normalize("NFKC", s).casefold().split())


def point(w, page, dim):
    box = w["bbox"]
    return ((box["x"] + box["w"]/2) / page["width"] * dim[0],
            (box["y"] + box["h"]/2) / page["height"] * dim[1])


def cell_text(words, page, dim, rect):
    left, top, right, bottom = rect
    pieces = []
    for word in words:
        x, y = point(word, page, dim)
        if left < x < right and top < y < bottom:
            pieces.append((round((y - top)/10), x, word["text"]))
    return " ".join(p[2] for p in sorted(pieces))


def printed_value(s):
    return re.sub(r"[\s$]", "", s)


def table_row(doc, label, amounts):
    # Require a unique horizontal run of distinct cells at the expected label.
    matches = []
    for el in doc["elements"]:
        if el["role"] != "table":
            continue
        index = {(c["row"], c["col"]): c["text"] for c in el["cells"]}
        for (i, j), text in index.items():
            if norm(text) == norm(label):
                matches.append([printed_value(index.get((i, j + k + 1), ""))
                                for k in range(len(amounts))])
    return len(matches) == 1 and matches[0] == amounts


def score(folder, detailed=False):
    reference = Path(__file__).with_name("visual.json").read_bytes()
    if hashlib.sha256(reference).hexdigest() != "0b4acda734d12a517f610c0522ceb563a2a42c3b56bbda4debe57a8fcdd6c464":
        raise ValueError("Reference inventory changed.")
    summary = {}
    for key, ref in json.loads(reference).items():
        data = json.loads((folder / (key + ".layout.json")).read_bytes())
        md = (folder / (key + ".md")).read_text()
        page = data["pages"][0]
        words = [w for w in page["words"] if not w.get("excluded") and not w.get("hidden")]
        meta = data["summary"]
        counts = Counter(rows=len(ref["rows"]), title_visible=int(norm(ref["title"]) in norm(md)))
        columns, dim = ref["columns"], ref["render"]
        if detailed:
            print(key, "tokens by visual row")
        for top, bottom, label, *amounts in ref["rows"]:
            cells = [cell_text(words, page, dim, (a,top,b,bottom))
                     for a,b in zip(columns,columns[1:])]
            if detailed:
                print(repr(label), repr(amounts), "=>", repr(cells))
            actual = [printed_value(cell) for cell in cells[1:]]
            correct = sum(a == b for a,b in zip(amounts, actual))
            named = norm(cells[0]) == norm(label)
            counts["name_at_source"] += int(named)
            counts["amounts"] += len(amounts)
            counts["amount_at_source"] += correct
            counts["row_at_source"] += int(named and correct == len(amounts))
            counts["exact_table_row"] += int(table_row(data["document"], label, amounts))
            counts["name_visible"] += int(norm(label) in norm(md))
            for amount in amounts:
                visible = re.search(r"(?<![0-9.,(\-])" + re.escape(amount) +
                                    r"(?![0-9.,)])", md) is not None
                counts["amount_visible"] += int(visible)
        summary[key] = dict(counts, ocr_pages=meta["ocr_pages"], roles=meta["roles"],
                            route=meta["routing"], words=len(page["words"]),
                            excluded=sum(bool(w.get("excluded")) for w in page["words"]),
                            visible_origins=Counter(w["origin"] for w in words))
    return summary


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("directory", type=Path)
    cli.add_argument("--details", action="store_true")
    args = cli.parse_args()
    print(json.dumps(score(args.directory, args.details), indent=2, sort_keys=True))
