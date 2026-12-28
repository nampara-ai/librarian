"""Independent evidence audit over original PDF word boxes, no prediction inputs."""

import hashlib
import json
from pathlib import Path

import fitz
from score import canonical, number

boundaries = {
    # x cutoff for row labels, first/last measured label baselines, header y, x intervals for measurements
    "act": (580, 65, 206, 53, [(588, 675), (695, 780)]),
    "ohio": (252, 76, 554, 59, [(468, 575)]),
    "us": (450, 157, 496, 122, [(480, 541)]),
    "treasury": (398, 153, 515, 119, [(401, 475), (490, 565)]),
}
spec = json.load(open("truth.json"))
assert (
    hashlib.sha256(Path("truth.json").read_bytes()).hexdigest()
    == Path("LOCK").read_text().strip()
)
total = 0
for key, meta in spec["sources"].items():
    path = Path(key + ".pdf")
    assert hashlib.sha256(path.read_bytes()).hexdigest() == meta["source_sha256"]
    doc = fitz.open(path)
    page = doc[meta["page"] - 1]
    words = sorted(page.get_text("words"), key=lambda w: (round(w[1]), w[0]))
    left, start, stop, hy, cols = boundaries[key]
    for field, (x0, x1) in enumerate(cols):
        heads = "".join(w[4] for w in words if x0 < w[0] < x1 and abs(w[1] - hy) < 1)
        expect = meta["columns"][field]
        assert canonical(heads) == canonical(expect), (key, heads, expect)
        boxes = [
            w
            for w in words
            if x0 < w[0] < x1 and start <= w[1] <= stop and number(w[4]) is not None
        ]
        facts = [f for f in spec["facts"] if f["source"] == key and f["field"] == field]
        assert len(boxes) == len(facts), (key, field, len(boxes), len(facts))
        for box, f in zip(boxes, facts, strict=True):
            assert box[4] == f["display"], (key, field, box, f)
            label = canonical(f["label"])
            items = [
                w for w in words if w[0] < left and box[1] - 2 <= w[1] <= box[1] + 34
            ]
            assert abs(items[0][1] - box[1]) < 2
            actual = ""
            for word in items:
                actual += canonical(word[4])
                if len(actual) >= len(label):
                    break
            assert actual == label, (key, f["row"], label, actual)
            total += 1
        print(key, field, len(boxes))
assert total == 94
print(
    "verified",
    total,
    "amount tokens, header strips and label contexts on original pages",
)
