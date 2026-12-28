"""Score strict financial ownership against the locked Treasury source API."""

import argparse
import json
import re
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

from blake3 import blake3
from treasury import MANIFEST, fingerprint, sha, token


def require(ok, message):
    if not ok:
        raise ValueError(message)


def verify(stem, source, doc, layout, report, log):
    digest = doc["source_blake3"]
    require(blake3((source / f"{stem}.pdf").read_bytes()).hexdigest() == digest, "Slice changed")
    receipt = log["result"]
    require(log["status"] == "parsed" and receipt["attempts"] == 1, "Expected fresh parse")
    require(blake3(layout).hexdigest() == receipt["layout_blake3"], "Layout changed")
    obj = json.loads(layout)
    require(
        digest == obj["source_blake3"] == receipt["source_blake3"] == report["source_blake3"],
        "Mixed sources",
    )
    require(
        not any(obj["summary"][k] for k in ("ocr_pages", "structure_pages", "model_calls")),
        "Expected native Fast read",
    )
    stats = obj["document"]["stats"]
    require(
        stats["unassigned_words"] == stats["duplicated_words"] == 0
        and stats["chars_in"] == stats["chars_out"] + stats["hyphens_removed"],
        "Native word accounting failed",
    )
    (page,) = obj["pages"]
    require(page["number"] == 1, "Expected one page")
    return len(page["words"])


def emitted(report, width, counts):
    ids, used = set(), set()
    for t in report["tables"]:
        require(t["page"] == 1 and t["id"] not in ids, "Invalid table identity")
        ids.add(t["id"])
        require(all(isinstance(c, list) for c in t["columns"]), "Malformed path")
        paths = [re.sub(r"(?<=year)1$", "", token(" ".join(c))) for c in t["columns"]]
        unit = bool(re.search(r"\bmillions?\b", t.get("unit", ""), re.I))
        for row in t["rows"]:
            # Table 4 can have a superscript 1 on the stub.
            label = re.sub(r"(?<=[a-z])1$", "", token(row["label"]))
            for j, (path, s) in enumerate(zip(paths, row["values"], strict=True)):
                if s is None:
                    continue
                require(isinstance(s, str) and Decimal(s).is_finite(), "Invalid decimal")
                refs = row["word_ids"][j] if "word_ids" in row else []
                require(all(type(i) is int and 0 <= i < width for i in refs), "Bad source address")
                counts["missing_amount_references"] += int(not refs)
                counts["reused_amount_references"] += int(bool(used.intersection(refs)))
                used.update(refs)
                yield label, path, Decimal(s), unit


def page_score(doc, report, width):
    labels = Counter(token(name) for name, _ in doc["rows"])
    paths = [token(c) for c in doc["columns"]]
    require(len(set(paths)) == len(paths), "Ambiguous publisher path")
    values, labeled, headed, expected = Counter(), Counter(), Counter(), {}
    omitted = set()
    for name, row in doc["rows"]:
        label = token(name)
        for path, value in zip(paths, row, strict=True):
            if value is None:
                if labels[label] == 1:
                    omitted.add((label, path))
                continue
            values[value] += 1
            labeled[label, value] += 1
            headed[path, value] += 1
            if labels[label] == 1:
                expected[label, path] = value
    out = Counter(
        pages=1,
        signed_printed=values.total(),
        eligible=len(expected),
        emitted=0,
        exact=0,
        wrong=0,
        multiple=0,
        unassigned=0,
        multiple_emissions=0,
        sign_only=0,
        negative_eligible=0,
        negative_exact=0,
        exact_with_million_marker=0,
        missing_amount_references=0,
        reused_amount_references=0,
        outside_keys=0,
        at_publisher_blank_or_small=0,
    )
    out["ambiguous_label_targets"] = values.total() - len(expected)
    got = defaultdict(list)
    raw, label_values, path_values = Counter(), Counter(), Counter()
    for label, path, value, unit in emitted(report, width, out):
        out["emitted"] += 1
        raw[value] += 1
        label_values[label, value] += 1
        path_values[path, value] += 1
        k = label, path
        if k in expected:
            got[k].append((value, unit))
        elif k in omitted:
            out["at_publisher_blank_or_small"] += 1
        else:
            out["outside_keys"] += 1
    out["signed_matched"] = (values & raw).total()
    out["stub_value_matched"] = (labeled & label_values).total()
    out["path_value_matched"] = (headed & path_values).total()
    outcome = {}
    for key, expected_value in expected.items():
        found = got.get(key, [])
        if not found:
            status = "unassigned"
        elif len(found) > 1:
            status = "multiple"
            out["multiple_emissions"] += len(found)
        elif found[0][0] == expected_value:
            status = "exact"
            out["exact_with_million_marker"] += int(found[0][1])
        else:
            status = "wrong"
            out["sign_only"] += int(found[0][0] == -expected_value)
        outcome[key] = status
        out[status] += 1
        if expected_value < 0:
            out["negative_eligible"] += 1
            out["negative_exact"] += int(status == "exact")
    require(
        sum(out[k] for k in ("exact", "wrong", "multiple", "unassigned")) == len(expected),
        "Key counts disagree",
    )
    require(
        sum(
            out[k]
            for k in (
                "exact",
                "wrong",
                "multiple_emissions",
                "outside_keys",
                "at_publisher_blank_or_small",
            )
        )
        == out["emitted"],
        "Emission counts disagree",
    )
    return out, outcome


def evaluate(root, key, layouts, reports):
    for directory, suffix in (
        (root / "pdfs", ".pdf"),
        (layouts, ".layout.json"),
        (reports, ".json"),
    ):
        names = {p.name for p in directory.glob("*" + suffix)}
        require(names == {stem + suffix for stem in key}, "Unexpected file set")
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = [json.loads(s) for s in log.splitlines()]
    index = {r["name"]: r for r in receipts}
    require(len(receipts) == len(index) and index.keys() == key.keys(), "Incomplete parse receipts")
    totals, by_case, by_table = Counter(), defaultdict(Counter), defaultdict(Counter)
    outcomes, files = {}, {}
    for stem, doc in sorted(key.items()):
        layout = (layouts / f"{stem}.layout.json").read_bytes()
        payload = (reports / f"{stem}.json").read_bytes()
        report = json.loads(payload)
        files[stem] = sha(layout), sha(payload)
        width = verify(stem, root / "pdfs", doc, layout, report, index[stem])
        counts, status = page_score(doc, report, width)
        totals.update(counts)
        by_case["legacy_encoding" if doc["date"] == "202309" else "poppler"].update(counts)
        by_table[str(doc["table"])].update(counts)
        outcomes.update({(stem, *k): v for k, v in status.items()})
    return dict(
        total=totals,
        by_table=by_table,
        by_source=by_case,
        artifacts_sha256=fingerprint(files),
        parse_log_sha256=sha(log),
    ), outcomes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument(
        "--arm", nargs=3, metavar=("NAME", "LAYOUTS", "REPORTS"), action="append", required=True
    )
    args = parser.parse_args()
    key = json.loads((args.root / "truth.json").read_bytes())
    digest = fingerprint(key)
    require(digest == json.loads(MANIFEST.read_bytes())["answers"], "Invalid answer set")
    arms, paired = {}, {}
    source = None
    for name, layouts, reports in args.arm:
        require(name not in arms, "Repeated arm")
        arms[name], current = evaluate(args.root, key, Path(layouts), Path(reports))
        if source is None:
            base, source = name, current
        else:
            require(source.keys() == current.keys(), "Mismatched target universe")
            paired[name] = Counter(f"{v}_to_{current[k]}" for k, v in source.items())
    result = dict(
        truth_sha256=digest,
        scorer_sha256=sha(Path(__file__).read_bytes()),
        preparer_sha256=sha(Path(__file__).with_name("treasury.py").read_bytes()),
        reference=base,
        arms=arms,
        paired=paired,
    )
    print(json.dumps(result, sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
