"""Check scoring against the native source and deliberate mutations."""

import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import pymupdf as pdf
from blake3 import blake3
from prepare import MANIFEST, fingerprint, printed, require

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from forensic_issuers import score  # noqa: E402


def verify(root):
    key = json.loads((root / "truth.json").read_bytes())
    require(fingerprint(key) == json.loads(MANIFEST.read_bytes())["lock"], "Changed key")
    counts = Counter()
    require(score.amount("(.8)") == "-0.8", "Fractional debit spelling")
    for name, doc in key.items():
        path = root / "pdfs" / (name + ".pdf")
        require(blake3(path.read_bytes()).hexdigest() == doc["source_blake3"], "Changed page")
        with pdf.open(path) as one:
            words = [
                dict(text=printed(t), bbox=dict(x=x0, y=y0, w=x1 - x0, h=y1 - y0))
                for x0, y0, x1, y1, t, *_ in one[0].get_text("words")
            ]
        rows = []
        for row in doc["rows"]:
            evidence = []
            for a, b, c, d in row["boxes"]:
                ids = []
                for i, w in enumerate(words):
                    pos = w["bbox"]
                    if a <= pos["x"] + pos["w"] / 2 < c and b <= pos["y"] + pos["h"] / 2 < d:
                        ids.append(i)
                evidence.append(ids)
            rows.append(dict(label=row["label"], values=row["values"], word_ids=evidence))
        t = dict(page=1, columns=[[y] for y in doc["years"]], rows=rows)

        def evaluate(table, doc=doc, words=words):
            return score.page(doc, words, dict(tables=[table]))[0]

        ideal = evaluate(t)
        require(ideal["eligible"] == ideal["exact"] == ideal["exact_supported"], "Reference error")
        require(ideal["physical_amount_agrees"] == ideal["emitted"], "Wrong printed value")
        counts.update(ideal)
        for mode in ("blank", "all"):
            injected = deepcopy(t)
            for claim, ref in zip(injected["rows"], doc["rows"], strict=True):
                for j, v in enumerate(ref["values"]):
                    if v is None and (mode == "all" or j in ref["blank"]):
                        claim["values"][j] = "0"
            n = evaluate(injected)["at_dash"]
            counts[mode + "_absence_check"] += n
            if mode == "all":
                require(n == ideal["dash_slots"], "Missing dash or blank claim")
        dup = deepcopy(t)
        dup["rows"] *= 2
        require(evaluate(dup)["multiple"] == ideal["eligible"], "Duplicate error")
        wrong = deepcopy(t)
        for row in wrong["rows"]:
            row["values"] = [v.removeprefix("-") if v else v for v in row["values"]]
        altered = evaluate(wrong)
        require(altered["sign_flip_only"] == altered["wrong"] == ideal["negative"], "Lost signs")
        require(altered["physical_wrong_polarity"] >= ideal["negative"], "Unlocated sign")
        bad = deepcopy(t)
        bad["columns"] = [doc["years"]] * len(doc["years"])
        require(evaluate(bad)["unassigned"] == ideal["eligible"], "Ambiguous years")
    require(counts["eligible"] == 1137 and counts["negative"] == 525, "Wrong endpoints")
    require(
        counts["blank_absence_check"] == 0 and counts["all_absence_check"] == 140, "Absence audit"
    )
    print(json.dumps(counts, sort_keys=True))


if __name__ == "__main__":
    verify(Path(sys.argv[1]))
