"""Adapt diagnostic figures to the pinned Federal Reserve endpoint, both arms."""

import argparse
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

from blake3 import blake3

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from record_reserve import frb_records as frb  # noqa: E402


def convert(data):
    for t in data["tables"]:
        records = []
        for row in t["rows"]:
            records.append(
                dict(
                    cells=[dict(col=0, text=row["label"])],
                    label_col=0,
                    figures=[
                        dict(col=j, decimal=v)
                        for j, v in enumerate(row["values"], 1)
                        if v is not None
                    ],
                )
            )
        yield dict(
            records=records, columns=[dict(col=j, path=p) for j, p in enumerate(t["columns"], 1)]
        )


def assess(reference, path, source):
    raw = path.read_bytes()
    a = json.loads(raw)
    if reference["file"] != frb.sha(source.read_bytes()):
        raise ValueError("Unexpected publisher page")
    if a["source_blake3"] != blake3(source.read_bytes()).hexdigest():
        raise ValueError("Source mismatch")
    tables = list(convert(a))
    summary, m = frb.compare(reference, tables)
    keys = {
        k: summary[k]
        for k in (
            "pages",
            "printed_rows",
            "exact",
            "exact_n",
            "wrong",
            "opposite_sign",
            "unassigned",
            "multiple",
            "label_value",
            "label_value_n",
            "path_value",
            "path_value_n",
            "ordered_values",
            "ordered_values_n",
        )
    }
    out = Counter(keys)
    # Precision companion for the *whole* emission. Repeated labels may
    # match coincidentally. Report them separately from unique-key recall.
    truth = Counter(
        (side, path, value)
        for side, values in reference["body"]
        for path, value in zip(reference["headers"], values, strict=True)
        if value is not None
    )
    reported = Counter((s, p, v) for s, fields in frb.predictions(tables) for p, v in fields)
    out["emitted"] = reported.total()
    out["multiset_matches"] = (reported & truth).total()
    out["outside_unique_endpoint"] = out["emitted"] - out["exact"] - out["wrong"]
    return out, m["exact"]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("truth_dir", type=Path)
    p.add_argument("baseline", type=Path)
    p.add_argument("candidate", type=Path)
    args = p.parse_args()
    truth = json.loads((args.truth_dir / "truth.json").read_bytes())
    if frb.fingerprint(truth) != frb.TRUTH:
        raise ValueError("Truth mismatch")
    totals = defaultdict(lambda: defaultdict(Counter))
    for arm in (args.baseline, args.candidate):
        if {p.stem for p in arm.glob("*.json")} != set(truth):
            raise ValueError("Incomplete inventory")
    for name, ref in truth.items():
        base, now = [
            assess(ref, arm / (name + ".json"), args.truth_dir / "pages" / (name + ".pdf"))
            for arm in (args.baseline, args.candidate)
        ]
        for k in ("all", ref["family"]):
            totals[k]["baseline"].update(base[0])
            totals[k]["candidate"].update(now[0])
            totals[k]["paired"].update(
                added=(now[1] - base[1]).total(),
                lost=(base[1] - now[1]).total(),
                pages_better=int(now[0]["exact"] > base[0]["exact"]),
                pages_worse=int(now[0]["exact"] < base[0]["exact"]),
            )
    print(json.dumps(dict(truth=frb.TRUTH, results=totals), sort_keys=True, indent=2))


if __name__ == "__main__":
    main()
