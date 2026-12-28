"""Break caption continuity and introduce conflicting scope in private copies."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

from measure import require, run, spans


def probe(layouts, reports, keyfile):
    summary = run(layouts, reports, keyfile)
    original = json.loads((reports / "east.json").read_bytes())
    doc = json.loads((layouts / "east.layout.json").read_bytes())
    sheet = doc["pages"][0]
    prior = original["tables"][0]
    updated = spans.adjust(doc, original, Counter())
    current = updated["tables"][0]
    suffix = prior["header_word_ids"][0][0]
    require(current["rows"] == prior["rows"] and updated != original, "Unexpected amount edits")
    require(set(suffix) <= set(current["context_word_ids"]), "Lost caption")
    require(spans.adjust(doc, updated, Counter()) == updated, "Non-idempotent recovery")
    detached = deepcopy(sheet)
    for i in suffix:
        detached["words"][i]["bbox"]["x"] += 35
    require(spans.centered(detached, prior) is None, "Separate caption text demoted")
    competing = deepcopy(prior)
    competing["header_word_ids"][2].insert(0, prior["header_word_ids"][4][0])
    competing["columns"][2].insert(0, prior["columns"][4][0])
    require(spans.centered(sheet, competing) is None, "Competing department ignored")
    shifted = deepcopy(sheet)
    for i in prior["header_word_ids"][1][0]:
        shifted["words"][i]["bbox"]["x"] += 42
    require(spans.centered(shifted, prior) is None, "Unsupported parent center")
    require(spans.centered(sheet, dict(prior, unit="percent")) is None, "Unit changed")
    return dict(
        reader=summary["reader"],
        key=summary["key"],
        artifacts=summary["artifacts"],
        checks=[
            "intact_amounts",
            "retained_caption",
            "idempotent",
            "separate_caption",
            "competing_department",
            "shifted_parent",
            "changed_unit",
        ],
    )


if __name__ == "__main__":
    print(json.dumps(probe(*map(Path, sys.argv[1:])), indent=2, sort_keys=True))
