"""Compare the ten supplied synthetic account-census sheets on two extraction paths.

Controls is the unpacked Finance-Bro-Controls directory. Native is a frozen
parser + records run with underscores removed from the PDF basenames.
"""

import argparse
import json
import sys
from collections import Counter
from copy import deepcopy
from decimal import Decimal
from pathlib import Path

import fitz
from blake3 import blake3

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent), str(HERE.parent / "forensic_witness")]
import cash  # noqa: E402
import context  # noqa: E402
import omissions  # noqa: E402
from forensic_receipts import census  # noqa: E402

ledger = cash.ledger
SPLIT = {"history", "close_header", "repeat_heading"}
CASES = sorted(
    SPLIT
    | {"baseline", "one_unit", "consecutive", "grouped", "asterisk", "ordinary", "single_schedule"}
)
LABEL = "Interest expense"


def source(payload, case):
    """Independently transcribe physical data lines, including the marked footnote."""
    pages = []
    expected = {}
    with fitz.open(stream=payload, filetype="pdf") as pdf:
        for n, page in enumerate(pdf, 1):
            words = []
            lines = {}
            for x, y, r, b, s, *_ in page.get_text("words"):
                words.append(
                    dict(
                        text=s,
                        bbox=dict(x=x, y=y, w=r - x, h=b - y),
                        size=11,
                        font="Helvetica",
                        origin="native",
                    )
                )
                lines.setdefault(round(y), []).append((x, s))
            pages.append(
                dict(
                    number=n, width=page.rect.width, height=page.rect.height, rules=[], words=words
                )
            )
            years = None
            block = 0
            for _, line in sorted(lines.items()):
                txt = [s for _, s in sorted(line)]
                if txt == ["2025", "2024", "2023"]:
                    years = txt
                    continue
                if n == 1 and case in SPLIT and txt[-3:] == ["2022", "2021", "2020"]:
                    years = txt[-3:]
                    continue
                if (
                    not years
                    or len(txt) < 4
                    or not all(any(c.isdigit() for c in w) for w in txt[-3:])
                ):
                    continue
                label = " ".join(txt[:-3])
                for col, t in enumerate(txt[-3:]):
                    d = t.rstrip("*").replace(",", "")
                    value = (
                        -Decimal(d[1:-1]) if d.startswith("(") and d.endswith(")") else Decimal(d)
                    )
                    expected[(n, label, col)] = (years[col], value)
                block += 1
            if block != 9 - int(n == 1 and case in SPLIT):
                raise ValueError("Control payload changed")
    return dict(pages=pages, source_blake3=blake3(payload).hexdigest()), expected


def direct(doc, h):
    stats = Counter()
    native = dict(tables=[], source_blake3=doc["source_blake3"], layout_blake3=h)
    base = context.run.bridge.combined(doc, native, stats)
    ledger.reader.verified(doc, base)
    rep = context.run.election.decide(doc, native, base, stats)
    rep.update(source_blake3=doc["source_blake3"], layout_blake3=h, mode="experimental")
    rep = context.certify.adjust(doc, rep, stats)
    return ledger.annual_rows.adjust(doc, ledger.spans.adjust(doc, rep, stats), stats)


def bare(index, label, lookup):
    try:
        return lookup(index, label)["row"]["page"]
    except ValueError:
        return None


def score(index, expected, lookup):
    counts = Counter(targets=len(expected), wrong_year=0, wrong_value=0, exact=0, held=0)
    seen = set()
    for r in index["rows"]:
        try:
            result = lookup(index, r["label"], row_address=r["address"])
        except ValueError:
            counts.update(held=len(r["cells"]))
            continue
        for c in result["row"]["cells"]:
            address = (r["page"], r["label"], c["column"])
            if address in seen or address not in expected:
                raise ValueError("Unexpected or duplicated result")
            seen.add(address)
            yr, val = expected[address]
            same = Decimal(c["value"]) == val
            counts.update(
                exact=int(yr == c["year"] and same),
                wrong_year=int(yr != c["year"]),
                wrong_value=int(not same),
            )
    counts.update(missing=len(expected) - len(seen) - counts["held"])
    return dict(counts=counts, bare=bare(index, LABEL, lookup))


def deletions(doc, report, h):
    """Drop each interior row from one complete schedule. Keep the other intact."""
    c = Counter()
    first = report["tables"][0]
    if len(first["rows"]) != 9 or len(report["tables"]) != 2:
        raise ValueError("Need complete paired schedules")
    for j in range(1, 8):
        test = deepcopy(report)
        name = test["tables"][0]["rows"].pop(j)["label"]
        idx = cash.index(doc, test, h)
        out = census.audit(doc, test, idx, Counter())
        surviving = next(r for r in idx["rows"] if r["page"] == 2 and r["label"] == name)
        original = ledger.lookup(idx, name, row_address=surviving["address"])
        current = census.lookup(out, name, row_address=surviving["address"])
        c.update(
            trials=1,
            prior_false_unique=int(bare(idx, name, ledger.lookup) == 2),
            now_false_unique=int(bare(out, name, census.lookup) == 2),
            explicit_preserved=int(original == current),
        )
    return c


def evaluate(case, doc, h, report, expected):
    before = cash.propose(doc, report, Counter())
    base = omissions.audit(cash.index(doc, before, h), doc["pages"], Counter())
    stats = Counter()
    revised = census.revise(doc, before, stats)
    after = omissions.audit(cash.index(doc, revised, h), doc["pages"], Counter())
    out = census.audit(doc, revised, after, stats)
    result = dict(
        original=score(base, expected, ledger.lookup),
        candidate=score(out, expected, census.lookup),
        decisions=stats,
    )
    if case in ("baseline", "ordinary"):
        result["deletions"] = deletions(doc, before, h)
    return result


def run(controls, native):
    panels = {}
    for case in CASES:
        payload = (controls / "census" / "measured" / (case + ".pdf")).read_bytes()
        doc, expected = source(payload, case)
        h = blake3(ledger.wire(doc)).hexdigest()
        tag = case.replace("_", "")
        raw = (native / "layouts" / (tag + ".layout.json")).read_bytes()
        layout = json.loads(raw)
        prior = json.loads((native / "result" / "reports" / (tag + ".json")).read_bytes())
        if doc["source_blake3"] != layout["source_blake3"]:
            raise ValueError("Mismatched source")
        panels[case] = dict(
            source=doc["source_blake3"],
            direct=evaluate(case, doc, h, direct(doc, h), expected),
            native=evaluate(case, layout, blake3(raw).hexdigest(), prior, expected),
        )
    totals = {}
    for arm in ("direct", "native"):
        cases = [p[arm] for p in panels.values()]
        totals[arm] = {key: Counter() for key in ("original", "candidate", "deletions")}
        for c in cases:
            for key in ("original", "candidate"):
                totals[arm][key].update(c[key]["counts"])
            if "deletions" in c:
                totals[arm]["deletions"].update(c["deletions"])
    return dict(
        script=ledger.reader.sha(Path(__file__)),
        policy=ledger.reader.sha(Path(census.__file__)),
        panels=panels,
        totals=totals,
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("--controls", "--native"):
        parser.add_argument(arg, type=Path, required=True)
    print(json.dumps(run(**vars(parser.parse_args())), indent=2, sort_keys=True))
