"""Confirm missing, qualified and absent scopes in three unabridged publisher reports."""

import argparse
import gzip
import json
import subprocess
from collections import Counter
from pathlib import Path

import scope
from blake3 import blake3

ledger = scope.ledger
pipeline = scope.pipeline
HERE = Path(__file__).resolve().parent
sha = ledger.reader.sha


def require(ok, what):
    if not ok:
        raise ValueError(what)


def read(path):
    return json.loads(path.read_bytes())


def lines(pdf, page):
    text = subprocess.check_output(
        ["pdftotext", "-layout", "-f", str(page), "-l", str(page), str(pdf), "-"],
        text=True,
        timeout=30,
    )
    return [" ".join(line.split()) for line in text.splitlines() if line.strip()]


def row(idx, page, label, at=0):
    return [r for r in idx["rows"] if r["page"] == page and r["label"] == label][at]


def query(doc, idx, r, issuer, unit):
    args = dict(issuer=issuer, unit=unit, row_address=r["address"])
    try:
        hit = scope.lookup(doc, idx, r["label"], **args)
    except ValueError:
        return False
    require(hit["row"] == r, "Row changed")
    return True


def check_signed(idx, r, printed):
    actual = pipeline.lookup(idx, r["label"], row_address=r["address"])
    require(r == actual["row"], "Unexpected addressed result")
    expected = [
        x.replace(",", "").replace("(", "-").replace(")", "") for x in printed.split() if x != "$"
    ]
    require(expected == [c["value"] for c in r["cells"]], "Signed line mismatch")
    return len(expected)


def positive(doc, before, after, pdf):
    page = 51
    paper = lines(pdf, page)
    issuer = "Johnson & Johnson and subsidiaries"
    require(
        paper[:4]
        == [
            issuer + " consolidated statements of",
            "comprehensive income",
            "(Dollars in Millions) (Note 1)",
            "2024 2023 2022",
        ],
        "Unexpected comprehensive income header",
    )
    observed = []
    cases = Counter()
    for label in ("Net earnings", "Other comprehensive income (loss)", "Comprehensive income"):
        r = row(after, page, label)
        text = next(x for x in paper if x.startswith(label + " ") and not x.startswith(label + ","))
        amounts = text[len(label) :].replace("$", "")
        n = check_signed(after, r, amounts)
        require([c["year"] for c in r["cells"]] == paper[3].split(), "Changed dates")
        cases.update(
            signed=n,
            before=n * query(doc, before, r, issuer, "millions"),
            after=n * query(doc, after, r, issuer, "millions"),
        )
        observed.append([int(c["value"]) for c in r["cells"]])
    for x, y, z in zip(*observed, strict=True):
        require(x + y == z, "Comprehensive income identity failed")
        cases.update(identities=1)
    require(cases["signed"] == cases["after"] == 9 and cases["before"] == 0, "Scope transfer")
    # Mutate metadata and caller conditions independently while retaining the page.
    t = after["tables"][r["table"]]
    proof = t["printed_caption"]
    challenges = [
        dict(title="Another issuer"),
        dict(unit="(Dollars in Thousands)"),
        dict(context_word_ids=proof["scale_words"]),
        dict(context_word_ids=proof["issuer_words"]),
        dict(ownership_review=["misplaced"]),
        dict(review=[*t["review"], "context_overlaps_previous_table"]),
        dict(header_page=page - 1),
    ]
    for override in challenges:
        candidate = dict(after, tables={**after["tables"], r["table"]: dict(t, **override)})
        require(not query(doc, candidate, r, issuer, "millions"), "Lost metadata accepted")
        cases.update(metadata_refused=1)
    require(not query(doc, after, r, issuer, "thousands"), "Bad scale released")
    require(not query(doc, after, r, "Johnson & Johnson", "millions"), "Incomplete issuer released")
    cases.update(caller_refused=2)
    return cases


def qualified(doc, before, after, pdf):
    page = 85
    issuer = "WHEELS UP EXPERIENCE INC."
    paper = lines(pdf, page)
    require(
        paper[:5]
        == [
            issuer,
            "CONSOLIDATED STATEMENTS OF OPERATIONS",
            "(In thousands, except share and per share data)",
            "Year Ended December 31,",
            "2025 2024 2023",
        ],
        "Unexpected qualified scale",
    )
    cases = Counter()
    label = "Basic and Diluted"
    matches = [i for i, t in enumerate(paper) if t.startswith(label + " ")]
    require(
        [paper[i - 1] for i in matches]
        == [
            "Net loss per share of Common Stock:",
            "Weighted-average shares of Common Stock outstanding:",
        ],
        "Lost dimensional cue",
    )
    for pos, n in enumerate(matches):
        r = row(before, page, label, pos)
        t = after["tables"][r["table"]]
        proof = t["printed_caption"]
        require(
            proof["issuer"] == issuer
            and proof["scale"] == paper[2]
            and not proof["uniform"]
            and not t["unit"],
            "Unsafe universal scale",
        )
        count = check_signed(after, r, paper[n][len(label) :])
        require(not query(doc, after, r, issuer, "thousands"), "Qualified row released")
        cases.update(addressed=count, qualified_refused=count)
    revenue = row(after, page, "Revenue")
    count = check_signed(after, revenue, next(s[7:] for s in paper if s.startswith("Revenue ")))
    require(not query(doc, after, revenue, issuer, "thousands"), "Universal scale assigned")
    cases.update(ordinary_monetary_refused=count)
    return cases


def absent(doc, before, after, pdf):
    label = "Cash payments for income taxes"
    cases = Counter()
    sets = []
    for page in (55, 60):
        paper = lines(pdf, page)
        require(
            paper[:3]
            == [
                "Year Ended December 31,",
                "2025 2024 2023",
                "SUPPLEMENTAL DISCLOSURE OF CASH FLOW INFORMATION",
            ],
            "Unexpected supplemental heading",
        )
        line = next(s for s in paper if s.startswith(label + " "))
        sets.append(line)
        r = row(before, page, label)
        n = check_signed(after, r, line[len(label) :])
        cases.update(addressed=n)
        for issuer in ("Urban Edge Properties", "Urban Edge Properties LP"):
            require(not query(doc, after, r, issuer, "thousands"), "Unsupported owner")
            cases.update(caller_refused=1)
    require(sets[0] == sets[1] and before == after, "Unbound identity changed")
    return cases


def process(study, key, root, check):
    receipt = read(root / (key + ".receipt"))
    rep = read(root / (key + ".report"))
    path = root / "layouts" / (key + ".layout.json")
    raw = path.read_bytes() if path.exists() else gzip.open(str(path) + ".gz").read()
    h = blake3(raw).hexdigest()
    doc = json.loads(raw)
    pdf = root / "pdfs" / (key + ".pdf")
    spec = read(HERE.parent / ("instance_" + study) / "inputs.json")["sources"][key]
    require(
        sha(pdf) == spec["sha256"] and blake3(pdf.read_bytes()).hexdigest() == doc["source_blake3"],
        "Wrong publisher PDF",
    )
    require(
        h == rep["layout_blake3"] and receipt["projection"] == ledger.digest(rep), "Unbound inputs"
    )
    require(receipt["index"] == ledger.digest(ledger.build(doc, rep, h)), "Changed incoming index")
    original, _ = pipeline.select(doc, rep, h, Counter())
    prior = ledger.digest(original)
    stats = Counter()
    derived = scope.attach(doc, rep, original, stats)
    require(ledger.digest(original) == prior, "Original changed")
    changes = []
    for k, t in original["tables"].items():
        if derived["tables"][k] != t:
            require(
                not t["title"] and not t["unit"] and not t["context_word_ids"],
                "Overwrote prior scope",
            )
            for field in t.keys() - {"title", "unit", "context_word_ids"}:
                require(t[field] == derived["tables"][k][field], "Changed other table fields")
            changes.append(t["page"])
    require(derived["rows"] == original["rows"], "Changed a financial row")
    require(scope.attach(doc, rep, derived, Counter()) == derived, "Unstable replay")
    return dict(
        source=spec["sha256"],
        projection=receipt["projection"],
        input=prior,
        output=ledger.digest(derived),
        changed=changes,
        pages=len(doc["pages"]),
        rows=len(original["rows"]),
        metadata=stats,
        cases=check(doc, original, derived, pdf),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for panel in ("finalpages", "dots9", "receipts10"):
        parser.add_argument(panel, type=Path)
    args = parser.parse_args()
    data = {
        key: process(study, key, getattr(args, study), test)
        for study, key, test in [
            ("finalpages", "u0", positive),
            ("dots9", "g001", qualified),
            ("receipts10", "k0", absent),
        ]
    }
    print(
        json.dumps(
            dict(
                documents=data,
                scope=sha(Path(scope.__file__)),
                script=sha(Path(__file__)),
                policy=pipeline.policy(),
            ),
            indent=2,
            sort_keys=True,
        )
    )
