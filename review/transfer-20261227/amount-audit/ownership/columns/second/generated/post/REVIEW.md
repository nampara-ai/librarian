# Accounting column review

The second pass returned 48 of 180 complete literal amounts, up from 14. Of the 34 gains, 17 restored a missing currency and 17 recovered previously withheld amounts. Every prior exact amount remained exact. The same 29 cells still had sign, fragment or multiple-reading errors. Ten additional readings retained the number and sign while dropping currency. Ninety-three amounts were withheld. All 156 control cells stayed unclaimed, including 42 standalone zero markers.

| Design | Exact | Currency omitted | Sign | Fragment | Multiple | Withheld |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Lakes | 25 | 1 | 1 | 0 | 0 | 3 |
| Medien | 9 | 6 | 0 | 0 | 0 | 15 |
| Trust | 14 | 3 | 0 | 0 | 0 | 13 |
| Alps | 0 | 0 | 0 | 0 | 0 | 30 |
| Market | 0 | 0 | 0 | 0 | 0 | 30 |
| Factory | 0 | 0 | 8 | 7 | 13 | 2 |

The 28 Factory errors concentrate on ASCII spaces within digit groups. Extraction often returned one side of a grouping space or treated the two groups as independent numbers. At indices 13 and 43 an additional read changed the classification from sign error to multiple readings. Both amounts remain incomplete. Alps uses Swiss apostrophes and Market uses Indian grouping. All 60 amounts on those sheets were withheld. Typeface, currency and layout also vary, so these counts cannot isolate causation.

## Representative cells

Indices are zero-based in the ordered target array. Each row has four positions in order, date or reference, Billed, Adjustments, Settled. The middle column preserves printed spaces.

| PDF and index | Printed | Returned |
| --- | --- | --- |
| Factory 1 | `- €566 941,14` | `941,14` |
| Factory 2 | `€321 897,52` | `321` and `897,52` |
| Factory 13 | `-€957 407,41` | `-€957` and `407,41` |
| Factory 43 | `€586 939,05-` | `€586` and `939,05-` |
| Lakes 27 | `$-458,775.64` | `-458,775.64` |
| Lakes 53 | `-662,335.84` | `662,335.84` |

Lakes 53 is the clearest polarity failure. The separate minus begins at x 147.750 and the first digit at x 255.232. Both share baseline y 682.394 in one ruled cell. Factory 1 also has a detached prefix and a grouping break. A safety check should withhold a bare magnitude when a credible same-cell sign remains unresolved. Check neighboring cells and placeholders before associating any detached mark.

## Reproducing the review

Use the frozen preview and direct JSON directories from the workspace. The preview SHA256 is 566787ce0412806046815cfbebc4db19bfb98d396db16cb81558e3f0935be1a4. The following check matches all 100 direct readings to the preview by literal value, glyph indices and sign indices. It also prints every affected source cell from the proof. Each direct file has findings first, followed by unchanged reads.

```python
from pathlib import Path
import json
def load(path):
    return json.loads(Path(path).read_bytes())

audit = load("second/results/generated.json")
proof = load("second/generated/proof.json")["designs"]
direct = {}
for name in proof:
    data = load(f"candidate/generated/{name}.json")
    direct[name] = data["findings"] + data["pages"][0]["unchanged"]
assert sum(map(len, direct.values())) == 100
for item in audit["readings"]:
    if item["arm"] == "after":
        r = direct[item["id"]][item["read"]]
        assert r["proposed"] == item["proposed"]
        for key in ("indices", "sign_indices"):
            assert r["cell"][key] == item[key]
for row in audit["rows"]:
    if row["after"] in ("exact", "empty"):
        continue
    name, index = row["id"], row["index"]
    print(name, index, proof[name]["parts"][index], row["after_read"])
```

For a fresh paired comparison, run `python3 -B second/generated/grade.py BEFORE_DIR candidate/generated result.json` after rebuilding the PDFs and collecting the two reports. Each input directory must contain one JSON per source PDF. The grader checks PDFium character ownership in each original file.
