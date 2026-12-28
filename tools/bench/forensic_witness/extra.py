"""Post-selection transcription agreement on extra pages. No signed target key is used here."""

import argparse
import gc
import hashlib
import json
import re
import subprocess
import unicodedata
from collections import Counter
from pathlib import Path

import context
import measure
import windows

ledger = context.ledger


def norm(s):
    # Preserve amount punctuation, signs, digits and case.
    return re.sub(r"[.·]{6,}", "", "".join(unicodedata.normalize("NFKC", s).split()))


def with_placeholders(row, columns, rows):
    """Diagnostic only. Insert literal printed long dashes in x order on the same line."""
    ids = [n for c in row["cells"] for n in c["words"]]
    line = rows[ids[0]]
    if any(rows[n] is not line for n in ids):
        return None
    marks = {w.i for w in line if w.t in ("\u2013", "\u2014") and w.i not in row["label_words"]}
    if not marks or len(columns) != len(row["cells"]) + len(marks):
        return None
    if [w.i for w in line if w.i in ids] != ids:
        return None
    slots = [c["words"][0] for c in row["cells"]]
    order = [w.i for w in line if w.i in marks or w.i in slots]
    if any(order[c["column"]] != c["words"][0] for c in row["cells"]):
        return None
    return norm(row["label"] + "".join(w.t for w in line if w.i in ids or w.i in marks))


def verify(panels):
    marked = set()
    files = {}
    counts = Counter()
    checks = {}
    for name, folder, receipt in panels:
        manifest = measure.read(context.HERE.parent / ("instance_" + name) / "inputs.json")
        summary = measure.read(Path(receipt))
        if summary["manifest"] != ledger.digest(manifest) or summary["script"] != ledger.reader.sha(
            Path(windows.__file__)
        ):
            raise ValueError("Unregistered panel")
        for k, spec in manifest["sources"].items():
            source = spec["sha256"]
            for off in range(len(spec.get("panels", [None]))):
                marked.add((source, spec["page"] + off))
            if summary["documents"][k]["decisions"]:
                files.setdefault(source, (Path(folder), k, summary["documents"][k]))
    for source, (folder, k, expected) in sorted(files.items()):
        verify_one(source, folder, k, expected, marked, counts, checks)
        gc.collect()
    return dict(stats=counts, checks=checks, script=ledger.reader.sha(Path(__file__)))


def verify_one(source, folder, k, expected, marked, counts, checks):
    f = folder / "pdfs" / (k + ".pdf")
    if ledger.reader.sha(f) != source:
        raise ValueError("Unregistered file")
    _, h, doc = context.read_one(folder, k)
    rep = measure.read(folder / (k + ".report"))
    if ledger.digest(rep) != expected["first"]:
        raise ValueError("Unregistered baseline")
    proposals = list(windows.reconcile(list(windows.windows(doc, rep, h)), Counter()))
    usage = Counter(n for span, _, _ in proposals for n in span)
    raw = hashlib.sha256()
    pages = {p["number"]: p for p in doc["pages"]}
    for span, idx, _ in proposals:
        if any(usage[n] != 1 for n in span):
            continue
        raw.update(bytes.fromhex(idx["projection"]))
        for n in span:
            if (source, n) in marked:
                continue
            text = subprocess.check_output(
                ["pdftotext", "-q", "-layout", "-f", str(n), "-l", str(n), str(f), "-"],
                text=True,
                timeout=30,
            )
            lines = [norm(line) for line in text.splitlines() if line.strip()]
            spans = Counter(
                "".join(lines[i : i + j])
                for i in range(len(lines))
                for j in range(1, min(len(lines) - i, 3) + 1)
            )
            local = Counter(pages=1)
            rows = {w.i: line for line in ledger.reader.physical.lines(pages[n]) for w in line}
            for row in idx["rows"]:
                if row["page"] != n:
                    continue
                cells = row["cells"]
                local.update(rows=1, amounts=len(cells), held=sum(bool(c["review"]) for c in cells))
                # Require a whole normalized row, including all the emitted signed tokens.
                words = pages[n]["words"]
                target = norm(
                    row["label"] + "".join(words[i]["text"] for c in cells for i in c["words"])
                )
                # Missing and extra dash tokens prevent a full match.
                if spans[target] == 1:
                    local.update(full_lines=1, full_amounts=len(cells))
                else:
                    columns = idx["tables"][row["table"]]["columns"]
                    expanded = with_placeholders(row, columns, rows)
                    if expanded and spans[expanded] == 1:
                        local.update(placeholder_lines=1, placeholder_amounts=len(cells))
            counts.update(local)
            checks[f"{k}@{n}"] = dict(source=source, stats=local)
    if raw.hexdigest() != expected["updated"]:
        raise ValueError("Changed proposals")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--panel", action="append", nargs=3, required=True)
    print(json.dumps(verify(parser.parse_args().panel), indent=2, sort_keys=True))
