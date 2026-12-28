"""Measure native punctuation runs and repeated caption/value coincidences."""

import json
import re
import sys
from collections import Counter
from pathlib import Path

from prepare import MANIFEST, fingerprint, norm, require


def profile(rows):
    names = Counter(norm(r["label"]) for r in rows)
    counts = Counter()
    # Length refers to the printed text after removing whitespace, irrespective
    # of whether the source exposes a separate word for each period.
    patterns = Counter()
    for r in rows:
        name = norm(r["label"])
        length = max((len(s) for s in re.findall(r"[.]+", "".join(r["label"].split()))), default=0)
        counts["rows"] += 1
        for n in (3, 6, 10, 20):
            counts[f"dots_ge_{n}"] += int(length >= n)
        for column, value in enumerate(r["values"]):
            if value is None:
                counts["absences"] += 1
                continue
            counts["targets"] += 1
            counts["on_leaders_ge_6"] += int(length >= 6)
            counts["at_repeated_name"] += int(names[name] > 1)
            patterns[name, column, value] += 1
    counts["same_caption_year_value"] = sum(v for v in patterns.values() if v > 1)
    return counts


if __name__ == "__main__":
    key = json.loads((Path(sys.argv[1]) / "truth.json").read_bytes())
    require(fingerprint(key) == json.loads(MANIFEST.read_bytes())["lock"], "Changed key")
    panels = {k: profile(doc["rows"]) for k, doc in key.items()}
    print(
        json.dumps(
            dict(pages=panels, total=sum(panels.values(), Counter())), indent=2, sort_keys=True
        )
    )
