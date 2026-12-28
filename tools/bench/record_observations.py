"""Experimental read-only measurement export from a Librarian records report.

Retain the printed decimal scale. These are dimensionless observations with
source addresses. Never feed them into monetary arithmetic or automatic
posting. This evaluator leaves the input, native parser and record API intact.
"""

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

NUMBER = re.compile(r"(?:0|[1-9][0-9]*|[1-9][0-9]{0,2}(?:,[0-9]{3})+)(?:\.([0-9]+))?")
IDENTIFIER = re.compile(
    r"\b(?:id|ids|isbn|isin|ticker|serial|identifier|phone|telephone|code|zip|postcode|"
    r"postal|routing|aba|iban|swift|ssn|ein|cusip|reference|ref|date|year|index\s+no)\b"
    r"|(?:account|invoice|policy|claim|case|file|employee|model|part|order)\s*(?:no\b|number\b|#)",
    re.IGNORECASE,
)
MARK = frozenset(("+", "-", "−", "(", ")", "%", "$", "£", "€", "¥", "₹"))


def scalar(raw):
    """Parse one whole printed decimal. No binary floating point or rounding."""
    token = raw.strip()
    if not token or len(token) > 40:
        return None
    neg = token[0] in ("(", "-", "−")
    if token.startswith("(") and token.endswith(")"):
        token = token[1:-1]
    elif token.startswith(("-", "−", "+")):
        token = token[1:]
    match = NUMBER.fullmatch(token)
    if not match:
        return None
    # A lone 1,234 is ambiguous between grouping and a decimal comma.
    if token.count(",") == 1 and "." not in token:
        return None
    return ("-" if neg else "") + token.replace(",", ""), len(match.group(1) or "")


def plain(cell):
    return (
        cell.get("rowspan", 1) == cell.get("colspan", 1) == 1
        and not cell.get("header")
        and not any(
            s.get("superscript") or s.get("strikeout") or s.get("subscript")
            for s in cell.get("spans", [])
        )
    )


def key(text):
    return " ".join(text.casefold().split())


def series(table):
    """A column is eligible only with repeated, unambiguous physical support."""
    # Each label, path and number must have a direct source. Never borrow a
    # header from a different column, even if a repeated sequence suggests it.
    columns = {c["col"]: c for c in table["columns"]}
    paths = {i: tuple(map(key, c["path"])) for i, c in columns.items()}
    path_count = Counter(paths.values())
    eligible = {
        i
        for i, p in paths.items()
        if p
        and all(p)
        and path_count[p] == 1
        and len(columns[i]["header_cells"]) == len(p)
        and not columns[i]["inferred_cells"]
        and not IDENTIFIER.search(" ".join(p))
    }
    rows = []
    for row in table["records"]:
        if row["role"] not in ("data", "total"):
            continue
        cells = [c for c in row["cells"] if c["text"].strip()]
        if len(cells) < 2 or any(c["text"].strip() in MARK for c in cells):
            continue
        # Optional, separately printed ordinals have to be consecutive.
        numbered = bool(re.fullmatch(r"[1-9][0-9]{0,5}[.)]?", cells[0]["text"].strip()))
        if numbered and (len(cells) < 3 or not plain(cells[0])):
            continue
        stub = cells[int(numbered)]
        if (
            not plain(stub)
            or not any(c.isalpha() for c in stub["text"])
            or row["label_col"] not in (None, stub["col"])
        ):
            continue
        ordinal = int(cells[0]["text"].strip().rstrip(".)")) if numbered else None
        rows.append((row, cells, stub, ordinal))
    if len(rows) < 2 or len({(s["col"], n is None) for _, _, s, n in rows}) != 1:
        return
    ids = [n for _, _, _, n in rows]
    if ids[0] is not None and any(b != a + 1 for a, b in zip(ids, ids[1:], strict=False)):
        return
    labels = Counter(key(s["text"]) for _, _, s, _ in rows)
    by_column = defaultdict(list)
    veto = set()
    for row, cells, stub, _ in rows:
        for c in cells:
            col = c["col"]
            if col <= stub["col"] or col not in eligible:
                continue
            raw = c["text"]
            val = scalar(raw)
            if val is None:
                # An inconsistent separator, symbol, or mixed unit can change
                # the meaning of otherwise plausible numbers in this series.
                if any(s.isnumeric() for s in raw):
                    veto.add(col)
                continue
            if not plain(c) or labels[key(stub["text"])] != 1:
                continue
            dec, scale = val
            by_column[col].append(
                dict(
                    element=table["element"],
                    page=table["page"],
                    row=row["row"],
                    col=col,
                    label_col=stub["col"],
                    label=stub["text"],
                    path=columns[col]["path"],
                    header_cells=columns[col]["header_cells"],
                    raw=raw,
                    decimal=dec,
                    scale=scale,
                )
            )
    for col, items in by_column.items():
        if col in veto or len(items) < 2:
            continue
        # Integer-only fields remain ambiguous with identifiers. Preserve
        # source cells and decline to project an entire such column.
        if not any(t["scale"] for t in items):
            continue
        yield from items


def export(report):
    if report["schema"] != "librarian-records-v1":
        raise ValueError("Expected a v1 records report")
    result = []
    for table in report["tables"]:
        result.extend(series(table))
    return {
        "schema": "librarian-observations-experiment-v1",
        "source_blake3": report["source_blake3"],
        "layout_blake3": report["layout_blake3"],
        "observations": result,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    data = json.loads(args.report.read_bytes())
    json.dump(export(data), sys.stdout, sort_keys=True, ensure_ascii=False)
    print()


if __name__ == "__main__":
    main()
