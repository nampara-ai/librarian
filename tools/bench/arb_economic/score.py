"""Score international transactions by complete path, label and distinct source line."""

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

from transactions import MANIFEST, account, check, digest, fold, sha

BENCH = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(BENCH), str(BENCH / "forensic_external")]
from forensic_external.score import measure as common_measure  # noqa: E402
from forensic_external.score import verify  # noqa: E402


def measure(doc, report, page):
    # A repeated account name has no resolved owner until the reader
    # supplies the printed line. Never infer line identity from an amount.
    lookup = defaultdict(list)
    reference = []
    for i, (stub, values) in enumerate(doc["rows"], doc["first_line"]):
        lookup[account(stub)].append(i)
        reference.append([f"{account(stub)}ordinal{i}end", values])

    def normalized(row):
        text = row["label"].strip()
        m = re.match(r"^(\d+)\.?\s*(?=[A-Za-z])", text)
        key = account(text[m.end() :] if m else text)
        prefix = row.get("prefix", "").strip().rstrip(".")
        nums = {int(v) for v in (prefix, m[1] if m else "") if v and v.isdecimal()}
        options = lookup.get(key, [])
        if not nums and len(options) == 1:
            nums.add(options[0])
        if len(nums) != 1 or not nums.issubset(options):
            return "unresolved"
        return f"{key}ordinal{nums.pop()}end"

    projected = []
    for t in report["tables"]:
        check(all(isinstance(c, list) for c in t["columns"]), "Bad path")
        cols = [[fold(" ".join(c))] for c in t["columns"]]
        rows = [dict(row, label=normalized(row)) for row in t["rows"]]
        projected.append(dict(t, columns=cols, rows=rows))
    source = dict(doc, rows=reference, columns=list(map(fold, doc["columns"])))
    return common_measure(source, dict(report, tables=projected), page)


def evaluate(root, key, layouts, reports):
    for folder, suffix in ((root / "pdfs", ".pdf"), (layouts, ".layout.json"), (reports, ".json")):
        check(
            {p.name for p in folder.glob("*" + suffix)} == {s + suffix for s in key},
            "Input inventory",
        )
    log = (layouts / "librarian-parse.jsonl").read_bytes()
    receipts = [json.loads(s) for s in log.splitlines()]
    index = {r["name"]: r for r in receipts}
    check(len(index) == len(receipts) and index.keys() == key.keys(), "Parse receipts")
    total, groups, by_date, states, artifacts = (
        Counter(),
        defaultdict(Counter),
        defaultdict(Counter),
        {},
        {},
    )
    for stem, doc in sorted(key.items()):
        payload = (layouts / (stem + ".layout.json")).read_bytes()
        data = (reports / (stem + ".json")).read_bytes()
        artifacts[stem] = sha(payload), sha(data)
        report = json.loads(data)
        verify(stem, root / "pdfs", doc, payload, report, index[stem])
        check(report["layout_blake3"] == index[stem]["result"]["layout_blake3"], "Wrong projection")
        check(
            not index[stem]["result"].get("already_parsed")
            and not index[stem]["result"].get("note"),
            "Native attempt",
        )
        counts, status = measure(doc, report, json.loads(payload)["pages"][0])
        total.update(counts)
        groups[doc["family"]].update(counts)
        by_date[doc["date"]].update(counts)
        states.update({(stem, *k): v for k, v in status.items()})
    return dict(
        total=total,
        by_family=groups,
        by_date=by_date,
        artifacts_sha256=digest(artifacts),
        parse_log_sha256=sha(log),
    ), states


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("root", type=Path)
    p.add_argument(
        "--arm", nargs=3, metavar=("NAME", "LAYOUTS", "REPORTS"), action="append", required=True
    )
    a = p.parse_args()
    key = json.loads((a.root / "truth.json").read_bytes())
    token = digest(key)
    check(token == json.loads(MANIFEST.read_bytes())["answers"], "Changed labels")
    arms, paired = {}, {}
    reference = None
    for name, layouts, reports in a.arm:
        check(name not in arms, "Arm names")
        arms[name], status = evaluate(a.root, key, Path(layouts), Path(reports))
        if reference is None:
            reference, prior = name, status
        else:
            check(prior.keys() == status.keys(), "Changed targets")
            paired[name] = Counter(f"{v}_to_{status[k]}" for k, v in prior.items())
    print(
        json.dumps(
            dict(
                truth_sha256=token,
                reference=reference,
                arms=arms,
                paired=paired,
                scorer_sha256=sha(Path(__file__).read_bytes()),
                preparer_sha256=sha(Path(__file__).with_name("transactions.py").read_bytes()),
            ),
            sort_keys=True,
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
