"""Compare Root's schedule revision using the transfer replay.rs outputs."""
import collections
import json
from pathlib import Path
import re
import sys

A, B = "2ea807b", "af6d684"
FAST = ("paired", "finance", "papers", "court", "official", "fontblind", "fontbench")
MODEL = ("slicecourt", "slicefinance", "sliceofficial", "slicepapers", "fontsprobe", "realocr")


def evidence(group):
    if group.startswith("alt"):
        return "894abf5-layout"
    if group in FAST:
        return "bounded-fast"
    if group == "realocr":
        return "bounded-standard"
    if group == "fontsprobe":
        return "fixed-standard"
    return "894abf5-standard"


def report(source, group):
    folder = source / evidence(group) / group.removeprefix("alt")
    original = sorted(folder.glob("*.layout.json"))
    assert original, folder
    ids = {p.name for p in original}
    tally = collections.Counter(files=len(ids))
    changed = []
    for rev in [A, B]:
        assert ids == {p.name for p in (Path("out")/rev/group).glob("*.layout.json")}, group
    for item in original:
        md = item.name.removesuffix(".layout.json")+".md"
        before, after = [Path("out")/rev/group for rev in [A, B]]
        docs = [json.loads((d/item.name).read_bytes())["document"] for d in (before, after)]
        tally["pages"] += len(docs[0]["pages"])
        assert len(docs[0]["pages"]) == len(docs[1]["pages"])
        if (folder/md).read_bytes() != (before/md).read_bytes():
            tally["before_vs_extraction_markdown_changed"] += 1
        if (before/md).read_bytes() != (after/md).read_bytes():
            tally["markdown_changed"] += 1
        tabs = [[e for e in doc["elements"] if e["role"] == "table"] for doc in docs]
        tally["tables_before"] += len(tabs[0])
        tally["tables_after"] += len(tabs[1])
        if docs[0] != docs[1]:
            tally["layout_changed"] += 1
            pages = sorted(set(t["page"] for side in tabs for t in side))
            for n in pages:
                pair = [[t for t in side if t["page"] == n] for side in tabs]
                if pair[0] == pair[1]:
                    continue
                tally["table_pages_changed"] += 1
                def numbers(tables):
                    return collections.Counter(x for t in tables for c in t["cells"]
                        for x in re.findall(r"[0-9]+", c["text"]))
                pre, post = map(numbers, pair)
                changed.append(dict(id=md[:-3], page=n,
                    tables=[[(t["rows"], t["cols"]) for t in side] for side in pair],
                    digit_runs_gained=sum((post-pre).values()), digit_runs_lost=sum((pre-post).values())))
    return dict(sorted(tally.items())), changed


if __name__ == "__main__":
    source = Path(sys.argv[1])
    for group in sys.argv[2:] or FAST+MODEL:
        counts, changed = report(source, group)
        print(json.dumps(dict(group=group, input=evidence(group), **counts, changes=changed)), flush=True)
