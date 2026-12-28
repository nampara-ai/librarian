"""Reading order and headings of parsed pages against the structure tags of their authors.

usage: tag_blocks.py BLOCKS.jsonl PAGES.jsonl...

BLOCKS is the output of the example `page_blocks` for PAGES. A block of the
author is a heading, a paragraph, a list item, a caption or a whole table. One
tenth of the files is left out and stays unseen; TEST=1 counts only that tenth.
PAIRS=FILE writes the figures of each page, to compare two runs.
"""
import collections
import json
import os
import sys
import zlib

BLOCKS = {"P", "LI", "Caption", "TOCI", "Note", "BlockQuote", "Title", "H"}


def heading(kind):
    return kind == "H" or kind == "Title" or len(kind) == 2 and kind[0] == "H" and kind[1].isdigit()


def authored(page):
    """The author's blocks in the order of the tree, with their words."""
    tags, home = page.get("tags") or [], {}
    for at, tag in enumerate(tags):
        above = tag.get("parent")
        above = above if above is not None and above < at else None
        outer = home.get(above)
        inside = outer is not None and tags[outer]["kind"] == "Table"
        block = tag["kind"] == "Table" or tag["kind"] in BLOCKS or heading(tag["kind"])
        home[at] = at if block and not inside else outer
    held = collections.defaultdict(list)
    for word, seen in enumerate(page["words"]):
        at = home.get(seen.get("tag"))
        if at is not None and not seen.get("excluded"):
            held[at].append(word)
    return [(tags[at]["kind"], held[at]) for at in sorted(held)]


def compare(blocks, page):
    place, role = {}, {}
    for kind, words in blocks:
        for word in words:
            place.setdefault(word, len(place))
            role.setdefault(word, kind)
    count = collections.Counter()
    spots = []
    for kind, words in authored(page):
        seen = sorted(place[w] for w in words if w in place)
        if not seen:
            continue
        # Words of other blocks between the words of this one: torn or mixed.
        count["blocks"] += 1
        count["whole"] += seen[-1] - seen[0] + 1 == len(seen)
        spots.append(seen[len(seen) // 2])
        if kind == "Table":
            continue
        titled = sum(role.get(w) in ("title", "heading") for w in words) * 2 > len(words)
        name = "headings" if heading(kind) else "others"
        count[name] += 1
        count[name + " called heading"] += titled
    rank = {spot: at for at, spot in enumerate(sorted(spots))}
    for a, b in zip(spots, spots[1:]):
        count["pairs"] += 1
        count["in order"] += a < b
        count["next"] += rank[b] == rank[a] + 1
    return count


def main():
    found = {}
    with open(sys.argv[1]) as file:
        for line in file:
            page = json.loads(line)
            found[page["name"], page["page"]] = page["blocks"]
    total, pages = collections.Counter(), {}
    for path in sys.argv[2:]:
        with open(path) as file:
            for line in file:
                document = json.loads(line)
                unseen = zlib.crc32(document["name"].encode()) % 10 == 0
                if unseen != bool(os.environ.get("TEST")):
                    continue
                for index, page in enumerate(document["input"]["pages"]):
                    if (document["name"], index) in found:
                        count = compare(found[document["name"], index], page)
                        pages[f"{document['name']} {index}"] = count
                        total += count
    share = lambda part, whole: f"{total[part]}/{total[whole]} {total[part] / max(total[whole], 1):.4f}"
    print(len(pages), "pages; blocks in one piece", share("whole", "blocks"),
          "; successive blocks in order", share("in order", "pairs"), ", directly", share("next", "pairs"),
          "; headings found", share("headings called heading", "headings"),
          ", others called heading", share("others called heading", "others"))
    if os.environ.get("PAIRS"):
        with open(os.environ["PAIRS"], "w") as file:
            json.dump(pages, file)


if __name__ == "__main__":
    main()
