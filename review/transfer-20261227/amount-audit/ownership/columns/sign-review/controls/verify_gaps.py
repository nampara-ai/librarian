"""Check both halves of each spacing twin against printed and physical evidence."""
from collections import Counter
import json
from pathlib import Path
import sys

import gaps
import run
from verify import check

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from screen import screen


def tally(reports):
    results = Counter()
    for path in sorted(reports.glob("*.json")):
        face, gap, label, signed = path.stem.split("_")
        _, truth, _ = gaps.make(face, int(gap), label, bool(int(signed)))
        doc = json.loads(path.read_bytes())
        slots = run.score(truth, doc)
        check(not slots["extra"] and not slots["findings"], path)
        review = list(screen(doc))
        flagged = {tuple(q["indices"]) for q in review if q["source"] == "unchanged"}
        for i, item in enumerate(slots["slots"]):
            role = "plain" if 2 <= i < 6 else "negative" if int(signed) else "positive"
            results[role, item["grade"]] += 1
            if item["grade"] == "wrong_sign":
                check(tuple(item["indices"]) in flagged, (path, item))
        check(all(not q.get("reused_dispute") for q in review), path)
    return results


if __name__ == "__main__":
    before, after = map(Path, sys.argv[1:])
    for key, directory in enumerate((before, after)):
        result = tally(directory)
        print(directory, result)
        expected = Counter({("plain", "exact"): 96, ("negative", "exact"): 48,
                            ("positive", "wrong_sign"): 48})
        if key:
            expected.update({("negative", "exact"): -16, ("negative", "withheld"): 16,
                             ("positive", "wrong_sign"): -32, ("positive", "withheld"): 32})
        check(result == expected, result)
