"""Independent typed-column and arithmetic controls for paired record readers.

No arguments writes the native HTML. Supply the trusted parse layout and one
or more absolute reader paths to measure the locked synthetic controls.
"""

import json
import subprocess
import sys
from collections import Counter
from hashlib import sha256
from pathlib import Path

from blake3 import blake3
from record_pressure import build


# First numeric slot. Y = year/date, I = reference, Q = quantity, ? = ambiguous.
# Every rightmost slot is a quantity. T marks an explicit sum, U an unresolved
# business label. D includes named entities. The symbols never enter the HTML.
def cases():
    suite = []
    for kind, title, first in [
        ("Y", "Date of issue", 20160719),
        ("Y", "Year built", 1967),
        ("Y", "Founded", 1886),
        ("I", "Order No.", 48705),
        ("I", "Mobile", 17604400011),
        ("I", "Member number", 5216),
        ("I", "Tax ID", 71934671),
        ("?", "Number", 104),
        ("?", "From", 2006),
        ("Q", "Number of orders", 1997),
        ("Q", "Year to date", 2014),
        ("Q", "Units", 1822),
        ("Q", "Yards", 2131),
    ]:
        spec = f"HLocation|{title}|Capacity"
        for i, label in enumerate(("Wells", "Dover", "Cairo")):
            spec += f";D{label}|{first + i}|{2009 + i}"
        suite.append((kind, spec))
    for heading, tail in [
        ("Supplier", "DTotal Cleaners LLC|44|100"),
        ("Case caption", "DGrand Total Holdings Ltd|41|77"),
        ("Brand", "DTotal fitness|31|54"),
        ("Client", "DSubtotal Materials Inc|76|33"),
        ("Product", "DTotal Balance|55|50"),
        ("Location", "UTotal North|55|50"),
        ("Line item", "UTotal Current|41|21"),
        ("Vendor", "TTotal|55|50"),
        ("Account", "TTotal Expenses|55|50"),
        ("Operations", "TSubtotal|55|50"),
        ("Office", "TGrand total|55|51"),
    ]:
        suite.append(("Q", f"H{heading}|Planned|Actual;DLima|25|30;DHollis|30|20;{tail}"))
    return suite


def evaluate(suite, tables, results):
    counts = Counter()
    for (kind, spec), raw, table in zip(suite, tables, results, strict=True):
        _, roles, source = build(spec)
        rows = table["records"]
        if raw["cells"] != [c for r in rows for c in r["cells"]] or raw["id"] != table["element"]:
            raise ValueError("Layout changed")
        projected = [(r["row"], c["col"], c["text"]) for r in rows for c in r["cells"]]
        if projected != [(i, j, s) for (i, j), (s, _) in source.items()]:
            raise ValueError("Source changed")
        counts["headers"] += table["header_rows"] == 1
        for i, (role, r) in enumerate(zip(roles, rows, strict=True)):
            if i == 0:
                continue
            counts["unexpected_stub"] += sum(f["col"] == 0 for f in r["figures"])
            for j, category in [(1, kind), (2, "Q")]:
                slot = [f for f in r["figures"] if f["col"] == j]
                counts[category + "_slots"] += 1
                if category != "Q":
                    counts[category + "_proposals"] += len(slot)
                    continue
                target = source[i, j][0] + ".00"
                observed = [(f["decimal"], f["parts"], f["header"], f["symbol"]) for f in slot]
                if not observed:
                    counts["Q_missing"] += 1
                elif observed == [(target, [j], [0, j], None)]:
                    counts["Q_exact"] += 1
                else:
                    counts["Q_wrong"] += 1
            counts[role + "_rows"] += 1
            counts[role + "_as_total"] += r["role"] == "total"
        for check in table["checks"]:
            last = check["total_row"]
            key = roles[last]
            counts[key + "_checks"] += 1
            if key == "T":
                expected = [str(100 * (n - int(source[last, j][0]))) for j, n in [(1, 55), (2, 50)]]
                counts["T_exact"] += (
                    check["first_row"] == 1
                    and check["headers"] == [[0, 1], [0, 2]]
                    and check["residuals"] == expected
                )
    return counts


def main():
    suite = cases()
    data = b"<p>Next schedule</p>".join(
        build(spec)[0].split(b"<body>")[1].split(b"</body>")[0] for _, spec in suite
    )
    data = b'<html><head><meta charset="utf-8"></head><body>' + data + b"</body></html>"
    pin = sha256(data + b"\0" + json.dumps(suite).encode()).hexdigest()
    if pin != "0d1feb0dd8f61ab85abce844e18de89f9417453001e85152c1b8a5e00d0af06b":
        raise ValueError(pin)
    if len(sys.argv) == 1:
        sys.stdout.buffer.write(data)
        return
    if len(sys.argv) < 3:
        raise SystemExit("Supply a layout and at least one reader")
    path = Path(sys.argv[1])
    raw = path.read_bytes()
    digest = blake3(raw).hexdigest()
    layout = json.loads(raw)
    if layout["source_blake3"] != blake3(data).hexdigest():
        raise ValueError("Unexpected document")
    tables = [e for e in layout["document"]["elements"] if e["role"] == "table"]
    for binary in sys.argv[2:]:
        run = subprocess.run(  # noqa: S603 - the caller supplies trusted readers
            [binary, "records", path, "--expect-layout", digest],
            capture_output=True,
            check=True,
            timeout=30,
        )
        report = json.loads(run.stdout)
        if report["layout_blake3"] != digest or report["source_blake3"] != layout["source_blake3"]:
            raise ValueError("Untrusted output")
        counts = evaluate(suite, tables, report["tables"])
        print(json.dumps({"pin": pin, "counts": counts}, sort_keys=True))


if __name__ == "__main__":
    main()
