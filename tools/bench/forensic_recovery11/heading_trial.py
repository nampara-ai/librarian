"""Replay the exposed FB-02 census on both inputs and record an indistinguishable pair."""

import argparse
import json
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from forensic_receipts import census_trial as trial  # noqa: E402
from forensic_receipts import pipeline
from forensic_recovery11 import heading, test_heading  # noqa: E402

ledger = trial.ledger


def evaluate(doc, rep, h, expected):
    incoming = pipeline.select(doc, rep, h, Counter())[0]
    stats = Counter()
    current, _ = heading.select(doc, rep, h, stats, pipeline.select)
    hypothetical = heading.revise(doc, rep, Counter(), hypothesis=True)
    if hypothetical is rep:
        alternative = current
    else:
        alternative = pipeline.select(doc, hypothetical, h, Counter())[0]
    return dict(
        layout=h,
        projection=ledger.digest(rep),
        output=ledger.digest(current),
        before=trial.score(incoming, expected, pipeline.lookup),
        guarded=trial.score(current, expected, pipeline.lookup),
        exploratory=trial.score(alternative, expected, pipeline.lookup),
        stats=stats,
    )


def ambiguity():
    doc, rep, h = test_heading.run("uncertain")
    current, _ = heading.select(doc, rep, h, Counter(), pipeline.select)
    alternative = pipeline.select(
        doc, heading.revise(doc, rep, Counter(), hypothesis=True), h, Counter()
    )[0]
    out = {}
    for name, idx in (("guarded", current), ("hypothesis", alternative)):
        wrong = unavailable = 0
        for label in ("Rental", "Fuel", "Storage charges", "Postal services"):
            try:
                row = pipeline.lookup(idx, label)["row"]
            except ValueError:
                unavailable += 3
                continue
            wrong += sum(
                c["year"] != y for c, y in zip(row["cells"], ("2015", "2007", "1991"), strict=True)
            )
        try:
            extra = len(pipeline.lookup(idx, "Freight expense")["row"]["cells"])
        except ValueError:
            extra = 0
        out[name] = dict(wrong_year=wrong, unavailable=unavailable, spurious=extra)
    return dict(
        source=doc["source_blake3"],
        assumption="the middle line is an irregular heading",
        results=out,
    )


def run(controls, native):
    counts = {
        arm: {method: Counter() for method in ("before", "guarded", "exploratory")}
        for arm in ("direct", "native")
    }
    cases = {}
    for name in trial.CASES:
        raw = (controls / "census/measured" / (name + ".pdf")).read_bytes()
        tag = name.replace("_", "")
        layout = (native / "layouts" / (tag + ".layout.json")).read_bytes()
        doc, expect = trial.source(raw, name)
        h = trial.blake3(ledger.wire(doc)).hexdigest()
        rep = json.loads((native / "result/reports" / (tag + ".json")).read_bytes())
        if doc["source_blake3"] != rep["source_blake3"]:
            raise ValueError("Control and parser inputs differ")
        results = cases[name] = dict(
            source=doc["source_blake3"],
            direct=evaluate(doc, trial.direct(doc, h), h, expect),
            native=evaluate(json.loads(layout), rep, trial.blake3(layout).hexdigest(), expect),
        )
        for arm, methods in counts.items():
            for method, c in methods.items():
                c.update(results[arm][method]["counts"])
    return dict(
        cases=cases,
        counts=counts,
        counterfactual=ambiguity(),
        policy=pipeline.policy(),
        files={
            p.name: ledger.reader.sha(p)
            for p in map(Path, (__file__, heading.__file__, test_heading.__file__, trial.__file__))
        },
    )


def synthetic():
    for width, at, scale in [(3, 4, 1.0), (4, 3, 0.9), (5, 5, 1.1)]:
        for variant in (
            "total",
            "error",
            "standalone",
            "period",
            "regular",
            "uncertain",
            "marked",
            "orphan",
            "unit",
        ):
            options = dict(n=width, at=at, scale=scale, edition=variant, payload_only=True)
            if variant in ("marked", "orphan", "unit"):
                options.update(marker=True, pair=True)
            if variant == "orphan":
                options["note"] = ""
            if variant == "unit":
                options["note"] = "* In thousands."
            yield variant + str(width), variant, width, test_heading.run(**options)


def prepare(dest):
    pdfs = dest / "pdfs"
    pdfs.mkdir(mode=0o700, parents=True)
    for name, _, _, payload in synthetic():
        (pdfs / (name + ".pdf")).write_bytes(payload)


def verify(native):
    details = {}
    counts = Counter()
    for name, variant, width, payload in synthetic():
        data = (native / "layouts" / (name + ".layout.json")).read_bytes()
        doc = json.loads(data)
        h = trial.blake3(data).hexdigest()
        rep = json.loads((native / "result/reports" / (name + ".json")).read_bytes())
        if doc["source_blake3"] != trial.blake3(payload).hexdigest():
            raise ValueError("Synthetic source changed")
        baseline = pipeline.select(doc, rep, h, Counter())[0]
        idx, stats = test_heading.observed(doc, rep, h)
        changed = baseline != idx
        counts["cases"] += 1
        counts["pages"] += len(doc["pages"])
        record = details[name] = dict(
            source=doc["source_blake3"],
            before=ledger.digest(baseline),
            output=ledger.digest(idx),
            changed=changed,
        )
        if variant not in ("total", "marked"):
            counts["controls"] += 1
            counts["control_changes"] += int(changed)
            continue
        counts[variant + "_trials"] += 1
        counts[variant + "_changes"] += int(changed)
        expected = (
            [-(133 + j * 27) for j in range(width)]
            if variant == "marked"
            else [2015, 2007, 1991, 1988, 1923][:width]
        )
        for arm, view in (("before", baseline), ("after", idx)):
            exact = 0
            wrong = 0
            for row in view["rows"]:
                if row["page"] != 1 or row["label"] != "Freight expense":
                    continue
                try:
                    address = pipeline.lookup(view, row["label"], row_address=row["address"])
                except ValueError:
                    continue
                for c in address["row"]["cells"]:
                    j = c["column"]
                    if c["year"] == str(2019 - j) and c["value"] == str(expected[j]):
                        exact += 1
                    else:
                        wrong += 1
            record[arm + "_exact"] = exact
            counts[arm + "_exact"] += exact
            counts[arm + "_wrong"] += wrong
        counts["targets"] += len(expected)
    return dict(
        cases=details,
        counts=counts,
        policy=pipeline.policy(),
        binaries=[s.split()[0] for s in (native / "start.log").read_text().splitlines()[:3]],
        files={
            p.name: ledger.reader.sha(p)
            for p in map(Path, (__file__, heading.__file__, test_heading.__file__))
        },
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path)
    parser.add_argument("--controls", type=Path)
    parser.add_argument("--generate", type=Path)
    opts = parser.parse_args()
    if opts.generate:
        prepare(opts.generate)
    elif opts.native:
        result = run(opts.controls, opts.native) if opts.controls else verify(opts.native)
        print(json.dumps(result, indent=2, sort_keys=True))
    else:
        parser.error("Supply --generate or --native")
