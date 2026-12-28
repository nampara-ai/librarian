"""Score the optional leader proposal independently of the locked candidate."""

import argparse
import json
from collections import Counter
from pathlib import Path

import leaders
import ledger
import score


def study(root, trial, inputs):
    manifest = json.loads(inputs.read_bytes())
    keys = json.loads((root / "truth.json").read_bytes())
    labels = json.loads((root / "label_boxes.json").read_bytes())
    score.require(
        score.fingerprint(keys) == manifest["lock"]
        and score.fingerprint(labels) == manifest["label_lock"],
        "Changed labels",
    )
    totals = {arm: Counter() for arm in ("previous", "proposed")}
    stats = Counter()
    for name, _, h, doc in ledger.reader.load_data(trial / "layouts", root / "pdfs"):
        old = json.loads((trial / "result" / "reports" / (name + ".json")).read_bytes())
        report = leaders.revise(doc, old, stats)
        stats.update(leaders.falsify(doc, old))
        score.require(
            len(doc["pages"]) == 1 and doc["source_blake3"] == keys[name]["source_blake3"],
            "Unexpected source",
        )
        for arm, current in (("previous", old), ("proposed", report)):
            index = ledger.build(doc, current, h)
            totals[arm].update(
                score.grade(keys[name], labels[name], doc["pages"][0]["words"], index["rows"])
            )
    score.require(totals["previous"]["pages"] == len(keys), "Missing pages")
    return dict(
        counts=totals,
        checks=stats,
        manifest=ledger.reader.sha(inputs),
        reader=ledger.reader.sha(Path(leaders.__file__)),
        scorer=ledger.reader.sha(Path(__file__)),
        base=json.loads((trial / "result" / "receipt.json").read_bytes()),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("root", "trial", "inputs"):
        parser.add_argument(arg, type=Path)
    print(json.dumps(study(**vars(parser.parse_args())), indent=2, sort_keys=True))
