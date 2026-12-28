"""List contested and grid-inferred signs in an audit-digits --amounts --cells report.

This is a local review list. It never emits a corrected amount. The source
report and PDF remain authoritative. A clean list gives no assurance about
other ownership methods, units, coverage or the contents of the document.
"""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path


def screen(report):
    findings = defaultdict(list)
    for item in report["findings"]:
        findings[item["page"]].append(item)
    seen = set()
    for page in report["pages"]:
        n = page["page"]
        if n in seen:
            raise ValueError("duplicate page")
        seen.add(n)
        if page["skipped"]:
            yield dict(page=n, source="skipped", reason=page["skipped"])
        disputes = page.get("disputed_signs", [])
        reserved = {d["sign_index"] for d in disputes}
        for d in disputes:
            yield dict(page=n, source="dispute", **d)
        changed = findings.pop(n, [])
        same = page["unchanged"]
        if len(same) + len(changed) != page["readable_runs"] or len(changed) != page["flagged"]:
            raise ValueError(f"incomplete inventory on page {n}")
        for source, group in (("unchanged", same), ("finding", changed)):
            for a in group:
                c = a["cell"]
                if a["page"] != n or not set(c["sign_indices"]).issubset(c["indices"]):
                    raise ValueError(f"invalid source indices on page {n}")
                overlap = sorted(reserved.intersection(c["indices"]))
                if c["ownership"] in ("parallel", "sequence") or overlap:
                    yield dict(page=n, source=source, rule=c["ownership"], bbox=a["bbox"],
                               indices=c["indices"], sign_indices=c["sign_indices"],
                               reused_dispute=overlap)
    if findings:
        raise ValueError("finding has no corresponding page")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("reports", type=Path, nargs="+")
    cli.add_argument("--summary", action="store_true")
    args = cli.parse_args()
    for path in args.reports:
        review = list(screen(json.loads(path.read_bytes())))
        if args.summary:
            record = dict(report=path.name, counts=Counter(x["source"] for x in review),
                          reused=sum(bool(x.get("reused_dispute")) for x in review))
        else:
            record = dict(report=path.name, review=review)
        print(json.dumps(record, sort_keys=True))


if __name__ == "__main__":
    main()
