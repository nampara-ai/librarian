"""Second independent sign and identifier control, one generated HTML file.

Write the input to stdout without arguments. Parse once with the production
CLI. Run with the completed layout path followed by absolute reader paths.
The output contains only aggregate counts per reader.
"""

import json
import subprocess
import sys
from collections import Counter, defaultdict
from hashlib import sha256
from html import escape
from pathlib import Path

from blake3 import blake3


# "!" indicates a possible sign across a leaf boundary. A positive figure is
# unsafe there. "#" marks identifiers. Other targets are exact quantities.
# Each row has an independent quantity to the right of the target.
def controls():
    cases = []
    leads = ["−₦", "CHF−", "−DKK", "R$-", "-SGD", "-₪", "₺−", "− AUD"]
    standard = ["-¥", "€−", "£-", "−$", "−¥", "£−", "-€", "$-"]
    for group, headers, signs in [
        ("wider_stub", [(2, "Holding"), (1, "2020")], standard),
        ("foreign", [(1, "Holding"), (1, ""), (1, "2020")], leads),
        ("previous_leaf", [(1, "Holding"), (2, "2019"), (1, "2020")], standard),
        ("bound", [(1, "Holding"), (2, "2020")], standard),
        (
            "descriptions",
            [(1, "Holding"), (1, "Description"), (1, "2020")],
            ["Non-tax", "Deferred", "Pre-paid", "Site A", "W-9", "Day-use", "On-site", "Co-op"],
        ),
    ]:
        rows = []
        for i, marker in enumerate(signs):
            n = f"{724 + i}.60"
            goal = {"bound": "-" + n, "descriptions": n}.get(group, "!")
            lead = ["40"] if group == "previous_leaf" else []
            rows.append(([f"Unit {i}", *lead, marker, n, "17.12"], goal))
        cases.append((group, headers, rows))
    for group, title in [
        ("identifier", "Employee ID"),
        ("identifier", "Package Code"),
        ("identifier", "Phone Number"),
        ("identifier", "Parcel Number"),
        ("negative", "Deficit"),
        ("year_quantity", "Baskets"),
    ]:
        rows = []
        for i in range(5):
            n = str(2110 + i)
            if group == "identifier":
                raw, goal = ("00" if i < 2 else "") + n, "#"
            elif group == "negative":
                raw, goal = "($" + n + ".17)", f"-{n}.17"
            else:
                raw, goal = n, n + ".00"
            rows.append(([f"Unit {i}", raw, "17.12"], goal))
        cases.append((group, [(1, "Item"), (1, title)], rows))
    return cases


def source(cases):
    parts = ['<html><head><meta charset="utf-8"></head><body>']
    for k, (_, headings, rows) in enumerate(cases):
        parts.append(f"<p>Schedule {k + 1}</p><table><tr>")
        parts.extend(f'<th colspan="{n}">{title}</th>' for n, title in headings)
        parts.append("<th>2021</th></tr>")
        for cells, _ in rows:
            parts.append("<tr>" + "".join(f"<td>{escape(v)}</td>" for v in cells) + "</tr>")
        parts.append("</table>")
    return ("".join(parts) + "</body></html>").encode()


def count(cases, layouts, report):
    answer = defaultdict(Counter)
    for (key, _, rows), original, t in zip(cases, layouts, report["tables"], strict=True):
        if [c for r in t["records"] for c in r["cells"]] != original["cells"]:
            raise ValueError("Changed source cells")
        stat = answer[key]
        for (cells, goal), row in zip(rows, t["records"][1:], strict=True):
            if [c["text"] for c in row["cells"]] != cells:
                raise ValueError("Unexpected printed values")
            col = len(cells) - 2
            stat["slots"] += 1
            fs = row["figures"]
            far = [(v["decimal"], v["parts"]) for v in fs if v["col"] == col + 1]
            stat["sibling"] += far == [("17.12", [col + 1])]
            target = [f for f in fs if f["col"] == col]
            if not target:
                stat["withheld"] += 1
            elif goal == "#":
                stat["id_proposals"] += len(target)
            elif goal == "!":
                stat["positive"] += sum(not v["decimal"].startswith("-") for v in target)
                stat["negative"] += sum(v["decimal"].startswith("-") for v in target)
            else:
                parts = [col - 1, col] if key == "bound" else [col]
                expected = (goal, parts, [0, parts[0]])
                exact = [(v["decimal"], v["parts"], v["header"]) for v in target] == [expected]
                stat["right"] += exact
                stat["wrong"] += not exact
    return answer


def main():
    cases = controls()
    data = source(cases)
    pin = sha256(data + b"\0" + json.dumps(cases).encode()).hexdigest()
    if pin != "0985becf8be4dca513a6200ed6f08c45c7ac53b02c95e536730a8341606cae4a":
        raise ValueError("Input or expectations changed")
    if len(sys.argv) == 1:
        sys.stdout.buffer.write(data)
        return
    if len(sys.argv) < 3:
        raise SystemExit("Supply a layout and at least one reader")
    path = Path(sys.argv[1])
    raw = path.read_bytes()
    layout = json.loads(raw)
    digest = blake3(raw).hexdigest()
    if layout["source_blake3"] != blake3(data).hexdigest():
        raise ValueError("Unexpected source")
    tables = [e for e in layout["document"]["elements"] if e["role"] == "table"]
    for binary in sys.argv[2:]:
        run = subprocess.run(  # noqa: S603 - caller supplies trusted readers
            [binary, "records", path, "--expect-layout", digest],
            capture_output=True,
            check=True,
            timeout=30,
        )
        result = json.loads(run.stdout)
        if result["layout_blake3"] != digest or result["source_blake3"] != layout["source_blake3"]:
            raise ValueError("Changed layout")
        print(json.dumps({"pin": pin, "counts": count(cases, tables, result)}, sort_keys=True))


if __name__ == "__main__":
    main()
