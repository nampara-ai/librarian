"""FB-02 paired lookup checks. Keep exhibits private and publish aggregate outcomes."""

import argparse
import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import fitz
from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "forensic_witness"))
import cash  # noqa: E402
import omissions  # noqa: E402
import ownership  # noqa: E402

ledger = ownership.ledger
HERE = Path(__file__).resolve().parent
SIGNS = {"bare": 1, "split": 2, "joined": 1, "absent": 1, "adjacent": 1}


def require(ok, what):
    if not ok:
        raise ValueError(what)


def inputs(root):
    yield "stacked", root / "custtest/measured/stacked.pdf"
    for s in ("mixed_scale", "same_scale"):
        yield s.replace("_", ""), root / f"custtest/mixed/{s}.pdf"
    for s in SIGNS:
        yield s, root / f"signtest/observed/{s}.pdf"


def adapter(path):
    # Re-extract the supplied PDFs. The diagnostic scripts are not executed.
    with fitz.open(path) as pdf:
        page = pdf[0]
        words = [
            dict(text=s, bbox=dict(x=x, y=y, w=r - x, h=b - y), size=11, origin="native")
            for x, y, r, b, s, *_ in page.get_text("words")
        ]
        sheet = dict(
            number=1, width=page.rect.width, height=page.rect.height, rules=[], words=words
        )
    doc = dict(pages=[sheet], source_blake3=blake3(path.read_bytes()).hexdigest())
    h = blake3(ledger.wire(doc)).hexdigest()
    rep = ledger.reader.project(doc, complete_paths=True)
    rep.update(source_blake3=doc["source_blake3"], layout_blake3=h, mode="experimental")
    return doc, h, rep


def arms(doc, h, rep):
    before = ledger.digest(rep)
    decision = cash.propose(doc, rep, Counter())
    old = omissions.audit(cash.index(doc, decision, h), doc["pages"], Counter())
    new = ownership.protect(doc, decision, old, Counter())
    require(before == ledger.digest(rep), "input mutation")
    require(new == ownership.protect(doc, decision, new, Counter()), "repeated gate")
    return {"prior": old, "candidate": new}


def intervention(rep, variant):
    p = deepcopy(rep)
    upper, lower = p["tables"]
    if variant in ("other_scale", "text_scale_only"):
        upper["unit"] = lower["unit"]
        upper["title"] = upper["title"].replace("millions", "thousands")
        if variant == "other_scale":
            upper["context_word_ids"][-2:] = lower["context_word_ids"][-2:]
    if variant in ("other_header", "text_year_only"):
        lower["columns"] = deepcopy(upper["columns"])
        if variant == "other_header":
            lower["header_word_ids"] = deepcopy(upper["header_word_ids"])
    return p


def lookup(idx, row):
    try:
        return ledger.lookup(idx, row["label"], row_address=row["address"])
    except ValueError:
        require(any(c["review"] for c in row["cells"]), "unexpected lookup failure")
        return None


def grade(idx, truth, mixed=False):
    counts = Counter()
    for row in idx["rows"]:
        result = lookup(idx, row)
        years, unit, values = truth[row["label"]]
        require(len(row["cells"]) == len(values), "partial row")
        for cell, year, v in zip(row["cells"], years, values, strict=True):
            require(cell["value"] == v, "amount drift")
            if result is None:
                counts["held"] += 1
            elif cell["year"] != year:
                counts["wrong_period"] += 1
            elif ownership.scales(result["scope"]["unit"]) != unit:
                counts["conflicting_scale" if mixed else "wrong_scale"] += 1
            else:
                counts["exact"] += 1
    require(sum(counts.values()) == 30, "schedule coverage")
    return counts


def sign_claim(doc, h, mode, keep):
    """Use printed border coordinates for an explicit proposal over either word stream."""
    words = doc["pages"][0]["words"]
    end = len(words) - 2
    ids = list(range(end - keep, end + 1))
    value, style = ownership.physical.parse("".join(words[i]["text"] for i in ids))
    row = dict(
        label="Reserve",
        prefix="",
        label_word_ids=[5],
        ordinal_word_ids=[],
        values=[None, value, "200"],
        formats=[None, style, "amount"],
        word_ids=[[6] if mode == "adjacent" else [], ids, [end + 1]],
        edges=[80, 165, 265, 365],
    )
    table = dict(
        id="t",
        title="Balances",
        unit="Thousands",
        context_word_ids=[0, 1],
        page=1,
        header_page=1,
        columns=[["2026"], ["2025"], ["2024"]],
        positions=[125, 225, 325],
        header_word_ids=[[[2]], [[3]], [[4]]],
        held_word_ids=[],
        review=[],
        rows=[row],
    )
    return dict(
        tables=[table], limits=[], withheld=[], layout_blake3=h, source_blake3=doc["source_blake3"]
    )


def exercise(name, doc, h, rep, truth):
    if name in SIGNS:
        outcomes = {}
        positive = name in ("adjacent", "absent")
        for k in range(SIGNS[name], -1, -1):
            if positive and not k:
                continue
            target = ("positive" if positive else "negative") if k == SIGNS[name] else "held"
            pair = {"expected": target}
            for arm, idx in arms(doc, h, sign_claim(doc, h, name, k)).items():
                result = lookup(idx, idx["rows"][0])
                if result:
                    amount = result["row"]["cells"][0]["value"]
                    pair[arm] = {"125": "positive", "-125": "negative"}[amount]
                else:
                    pair[arm] = "held"
            require(pair["candidate"] == target, (name, k))
            outcomes[str(k)] = pair
        return dict(natural_tables=len(rep["tables"]), proposals=outcomes)
    if name != "stacked":
        findings = {
            k: grade(idx, truth, name == "mixedscale") for k, idx in arms(doc, h, rep).items()
        }
        expected = Counter(exact=9, held=21) if name == "mixedscale" else Counter(exact=30)
        require(findings["candidate"] == expected, name)
        return findings
    results = {}
    for variant, held in (
        ("clean", 0),
        ("text_year_only", 0),
        ("text_scale_only", 21),
        ("other_scale", 21),
        ("other_header", 9),
    ):
        try:
            idxs = arms(doc, h, intervention(rep, variant))
        except ValueError as e:
            if variant != "text_year_only" or str(e) != "Untraceable heading":
                raise
            results[variant] = {"rejected": str(e)}
            continue
        results[variant] = {k: grade(idx, truth) for k, idx in idxs.items()}
        require(results[variant]["candidate"] == Counter(exact=30 - held, held=held), variant)
    return results


def run(root, native):
    files = dict(inputs(root))
    clean = root / "custtest/measured/clean.json"
    truth = {
        r["label"]: ([v[0] for v in t["columns"]], ownership.scales(t["unit"]), r["values"])
        for t in json.loads(clean.read_bytes())["tables"]
        for r in t["rows"]
    }
    require(len(truth) == 10, "registered rows")
    data = {
        "adapter": {},
        "sources": {k: ledger.reader.sha(p) for k, p in files.items()},
        "reference": ledger.reader.sha(clean),
        "code": {p.name: ledger.reader.sha(p) for p in (Path(__file__), Path(ownership.__file__))},
    }
    for name, path in files.items():
        data["adapter"][name] = exercise(name, *adapter(path), truth)
    if native:
        seen = {}
        for name, _, h, doc in ledger.reader.load_data(
            native / "layouts", native.parent / "controls/pdfs"
        ):
            if name not in files:
                continue
            require(
                blake3(files[name].read_bytes()).hexdigest() == doc["source_blake3"], "wrong source"
            )
            report = json.loads((native / "result/reports" / (name + ".json")).read_bytes())
            require(
                (doc["source_blake3"], h) == (report["source_blake3"], report["layout_blake3"]),
                "wrong report",
            )
            seen[name] = exercise(name, doc, h, report, truth)
        require(seen.keys() == files.keys(), "native inventory")
        data["native"] = seen
    return data


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--controls", required=True, type=Path)
    cli.add_argument("--native", type=Path, help="native/ next to controls/pdfs/")
    args = cli.parse_args()
    print(json.dumps(run(args.controls, args.native), indent=2, sort_keys=True))
