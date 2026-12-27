"""Replay counterfactual proposals on synthetic numeric tables with known source cells."""
import argparse
from collections import Counter
import copy
import html
import json
from pathlib import Path
import subprocess
import tempfile

from table_student import matrix, norm


def variants(ref):
    yield "correct", ref
    for kind in ("swap_columns", "swap_rows", "wrong_year", "missing", "invented", "fused"):
        data = copy.deepcopy(ref)
        r = data[1]
        if kind == "swap_columns":
            r[1], r[2] = r[2], r[1]
        elif kind == "swap_rows":
            r[1], data[2][1] = data[2][1], r[1]
        elif kind == "wrong_year":
            data[0][1], data[0][2] = data[0][2], data[0][1]
        elif kind == "missing":
            r[1] = ""
        elif kind == "invented":
            r[1] = "$922337.49"
        else:
            r[1], r[2] = r[1] + " " + r[2], ""
        if data != ref:
            yield kind, data


def transcript(grid):
    html_rows = []
    for n, row in enumerate(grid):
        tag = "td" if n else "th"
        fields = "".join(f"<{tag}>{html.escape(s)}</{tag}>" for s in row)
        html_rows.append("<tr>" + fields + "</tr>")
    return "![table](0,0,1000,1000) <table>" + "".join(html_rows) + "</table>"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("pdfium", type=Path)
    parser.add_argument("training", type=Path)
    args = parser.parse_args()
    scores = {}
    with tempfile.TemporaryDirectory() as td:
        folder = Path(td)
        truth = {}
        for pdf in sorted(args.training.glob("???.pdf")):
            ref = json.loads(pdf.with_suffix(".json").read_text())
            for kind, reply in variants(ref):
                key = pdf.stem + "-" + kind
                truth[key] = kind, [[norm(s) for s in row] for row in ref]
                (folder / (key + ".txt")).write_text(transcript(reply))
                (folder / (key + ".pdf")).write_bytes(pdf.read_bytes())
        result = subprocess.check_output([args.binary, args.pdfium, folder, *sorted(folder.glob("*.pdf"))])
        for line in result.splitlines():
            record = json.loads(line)
            kind, expected = truth.pop(record["id"])
            counters = scores.setdefault(kind, Counter())
            counters["attempts"] += 1
            if record["teacher"] is None:
                counters["declined"] += 1
            elif matrix(record["teacher"]) == expected:
                counters["exact"] += 1
            else:
                counters["incorrect_adoptions"] += 1
            counters["exact_native"] += matrix(record["fast"]) == expected
        if truth or not scores:
            raise ValueError("incomplete replay")
    print(json.dumps(scores, indent=2))


if __name__ == "__main__":
    main()
