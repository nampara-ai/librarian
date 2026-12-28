"""Score the known source itself and force mutation failures without reader access."""

import copy
import json
import sys
from pathlib import Path

from prepare import MANIFEST, fingerprint, require
from score import page


def main():
    key = json.loads((Path(sys.argv[1]) / "truth.json").read_bytes())
    require(fingerprint(key) == json.loads(MANIFEST.read_bytes())["lock"], "Bad key")
    eligible = negative = 0
    for doc in key.values():
        words = []
        rows = []
        for r in doc["rows"]:
            row = dict(label=r["label"], values=r["values"], word_ids=[])
            rows.append(row)
            for b, v in zip(r["boxes"], r["values"], strict=True):
                if v is None:
                    row["word_ids"].append([])
                    continue
                row["word_ids"].append([len(words)])
                words.append(
                    dict(
                        text="(" + v[1:] + ")" if v.startswith("-") else v,
                        bbox=dict(x=b[0], y=b[1], w=b[2] - b[0], h=b[3] - b[1]),
                    )
                )
        table = dict(page=1, columns=[[y] for y in doc["years"]], rows=rows)

        def run(t, doc=doc, words=words):
            return page(doc, words, dict(tables=[t]))[0]

        c = run(table)
        require(c["eligible"] == c["exact"] == c["exact_supported"], "Ideal source")
        require(c["physical_amount_agrees"] == c["emitted"], "Physical source")
        eligible += c["eligible"]
        negative += c["negative"]
        t = copy.deepcopy(table)
        for row in t["rows"]:
            row["values"] = [v[1:] if v and v.startswith("-") else v for v in row["values"]]
        m = run(t)
        require(m["sign_flip_only"] == m["wrong"] == c["negative"], "Sign check")
        require(m["physical_wrong_polarity"] >= c["negative"], "Physical sign check")
        t = copy.deepcopy(table)
        t["rows"] *= 2
        require(run(t)["multiple"] == c["eligible"], "Duplicate check")
        t = copy.deepcopy(table)
        t["columns"] = [["2021", "2023"]] * 3
        require(run(t)["unassigned"] == c["eligible"], "Year check")
    require((eligible, negative) == (489, 215), "Unexpected endpoints")
    print(
        f"Passed {eligible} references, {negative} negative targets, duplicates and ambiguous years"
    )


if __name__ == "__main__":
    main()
