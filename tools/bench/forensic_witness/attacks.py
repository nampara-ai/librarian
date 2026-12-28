"""Exercise explicit financial lookups after controlled in-memory projection edits.

Each trial starts from the unaltered report and layout. Diagnostics identifying a
document and affected row go to stderr. Store that stream privately. The JSON on
stdout contains counters and fingerprints. An attack is a deliberately altered
proposal and contributes no native extraction credit.
"""

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from itertools import pairwise
from pathlib import Path

import custody

ledger = custody.ledger
reader = ledger.reader
SCALE = re.compile(r"\b(thousand|million|billion)s?\b", re.I)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def accessible(index, row):
    try:
        result = ledger.lookup(index, row["label"], row_address=row["address"])
    except ValueError:
        return False
    require(result["row"] == row, "Wrong occurrence returned")
    return True


def mutations(table, page):
    """Use the first eligible scale and year per table, then test local ownership."""
    words = page["words"]
    rows = table["rows"]

    def first(j):
        return next((i for i, r in enumerate(rows) if r["values"][j] is not None), None)

    unit = table["unit"]
    match = SCALE.search(unit)
    if match and rows:
        altered = deepcopy(table)
        old = match.group()
        new = "thousands" if old.lower().startswith("million") else "millions"
        for field in ("title", "unit"):
            altered[field] = altered[field].replace(old, new)
        target = next(
            (
                (i, j)
                for i, r in enumerate(rows)
                for j, v in enumerate(r["values"])
                if v is not None
            ),
            None,
        )
        if target:
            yield "scale", altered, *target, "context_text"

    # Use a year printed inside another row's caption as a column heading.
    # Retain increasing X so the earlier left-to-right check cannot detect it.
    if table["header_page"] == page["number"]:
        years, bad = ledger.dates(table, page)
        if years and not bad:
            candidates = [
                k
                for r in rows
                for k in r["label_word_ids"]
                if re.fullmatch(r"[12]\d{3}", words[k]["text"]) and words[k]["text"] not in years
            ]
            for k in candidates:
                altered = deepcopy(table)
                altered["columns"][0] = [words[k]["text"]]
                altered["header_word_ids"][0] = [[k]]
                if not ledger.dates(altered, page)[1] and first(0) is not None:
                    yield "year", altered, first(0), 0, "period_evidence"
                    break

    # Remove a separate sign from the proposal. Both the positive substring
    # and the original marks remain present in the physical document.
    for i, r in enumerate(rows):
        for j, (v, ids) in enumerate(zip(r["values"], r["word_ids"], strict=True)):
            if v is None or Decimal(v) >= 0 or len(ids) < 2:
                continue
            raw = [words[k]["text"].strip() for k in ids]
            if raw[0] == "(" and raw[-1] == ")":
                keep, kind, reason = slice(1, -1), "parentheses", "omitted_parenthesis"
            elif raw[0].translate(reader.physical.NEG) == "-":
                keep, kind, reason = slice(1, None), "prefix", "omitted_minus"
            elif raw[-1].translate(reader.physical.NEG) == "-":
                keep, kind, reason = slice(None, -1), "suffix", "omitted_minus"
            else:
                continue
            parsed = reader.physical.parse("".join(raw[keep]))
            if not parsed or Decimal(parsed[0]) != -Decimal(v):
                continue
            altered = deepcopy(table)
            record = altered["rows"][i]
            record["word_ids"][j] = ids[keep]
            record["values"][j], record["formats"][j] = parsed
            yield kind, altered, i, j, reason

    # Search adjacent pairs for the subset whose foreign amount still passes
    # the old label and column tests. Score each vulnerable direction alone.
    for i, (a, b) in enumerate(pairwise(rows)):
        for j, (x, y) in enumerate(zip(a["values"], b["values"], strict=True)):
            if x is None or y is None or Decimal(x) == Decimal(y):
                continue
            for ix, dst, src in ((i, a, b), (i + 1, b, a)):
                labels = [ledger.point(words[k]) for k in dst["label_word_ids"]]
                if ledger.issues(words, labels, src["word_ids"][j], j, table["positions"]):
                    continue
                altered = deepcopy(table)
                left, right = altered["rows"][i : i + 2]
                for field in ("values", "formats", "word_ids"):
                    left[field][j], right[field][j] = right[field][j], left[field][j]
                yield "neighbor", altered, ix, j, "label_body"


def check(name, doc, h, report, stats):
    prior = ledger.build(doc, report, h)
    audited = custody.audit(doc, report, h)
    stats.update(documents=1, tables=len(report["tables"]), rows=len(prior["rows"]))
    for a, b in zip(prior["rows"], audited["rows"], strict=True):
        require(a["address"] == b["address"], "Changed row identity")
        before, after = accessible(prior, a), accessible(audited, b)
        require(before or not after, "Unexpectedly released a held row")
        stats.update(
            prior_open=int(before),
            verified_open=int(after),
            new_row_holds=int(before and not after),
        )
        for c, d in zip(a["cells"], b["cells"], strict=True):
            require(
                c == dict(d, review=c["review"]) and set(c["review"]) <= set(d["review"]),
                "Changed source cell",
            )
            added = set(d["review"]) - set(c["review"])
            if added:
                print(
                    "control",
                    name,
                    b["table"],
                    b["row"],
                    d["column"],
                    sorted(added),
                    file=sys.stderr,
                )
            stats.update(
                cells=1,
                prior_held=int(bool(c["review"])),
                verified_held=int(bool(d["review"])),
                new_cell_holds=int(not c["review"] and bool(d["review"])),
            )
    pages = {p["number"]: p for p in doc["pages"]}
    for ti, t in enumerate(report["tables"]):
        for kind, mutated, i, j, reason in mutations(t, pages[t["page"]]):
            probe = dict(report, tables=list(report["tables"]))
            probe["tables"][ti] = mutated
            stats[kind + "_trials"] += 1
            for key, out in (
                ("prior", ledger.build(doc, probe, h)),
                ("verified", custody.audit(doc, probe, h)),
            ):
                row = next(r for r in out["rows"] if r["table"] == t["id"] and r["row"] == i)
                cell = next(c for c in row["cells"] if c["column"] == j)
                allowed = accessible(out, row)
                stats[kind + "_" + key + "_accepted"] += int(allowed)
                if key == "verified":
                    if allowed or reason not in cell["review"]:
                        print("inspect", name, t["id"], i, j, kind, cell["review"], file=sys.stderr)
                    stats[kind + "_specific_veto"] += int(reason in cell["review"])


def run(layouts, pdfs, result):
    stats = Counter()
    scripts = [Path(__file__), Path(custody.__file__), Path(ledger.__file__), Path(reader.__file__)]
    before = {p.name: reader.sha(p) for p in scripts}
    receipt = json.loads((result / "receipt.json").read_bytes())
    inventory = hashlib.sha256()
    for name, _, h, doc in reader.load_data(layouts, pdfs):
        raw = (result / "reports" / (name + ".json")).read_bytes()
        inventory.update(hashlib.sha256(raw).digest())
        check(name, doc, h, json.loads(raw), stats)
    require(
        receipt["current"] == inventory.hexdigest()
        and stats["documents"]
        == receipt["stats"]["documents"]
        == len(list((result / "reports").glob("*.json"))),
        "Input inventory changed",
    )
    require(before == {p.name: reader.sha(p) for p in scripts}, "Reader changed during run")
    return dict(projection=receipt["current"], scripts=before, stats=stats)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("layouts", "pdfs", "result"):
        parser.add_argument(key, type=Path)
    args = parser.parse_args()
    print(json.dumps(run(**vars(args)), sort_keys=True, indent=2))
