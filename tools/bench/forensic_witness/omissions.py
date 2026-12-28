"""Test an additional read gate for partly omitted financial rows, using layout text only."""

import argparse
import hashlib
import json
from collections import Counter
from copy import deepcopy
from itertools import pairwise
from pathlib import Path

import custody
import views

ledger = custody.ledger
physical = ledger.reader.physical
HERE = Path(__file__).resolve().parent
DATA = HERE.parents[2] / "review/records/witness"


def headings(table, page):
    years, bad = ledger.dates(table, page)
    if bad or len(years) < 2:
        return ()
    words = page["words"]
    return tuple(
        next(
            ledger.point(words[i])[0]
            for g in groups
            for i in g
            if ledger.annual([words[i]["text"]]) == year
        )
        for year, groups in zip(years, table["header_word_ids"], strict=True)
    )


def unclaimed(row, xs, lines):
    """Locate residual digits on the line of a retained figure, inside its printed year grid."""
    if not xs or len(row["cells"]) >= len(xs) or not row["cells"]:
        return []
    ids = {i for c in row["cells"] for i in c["words"]}
    line = lines[next(iter(ids))]
    if any(lines[i] is not line for i in ids):
        return []
    ids.update(row["label_words"] + row["ordinal_words"] + row["local_heading_words"])
    known = {c["column"] for c in row["cells"]}
    pitch = min(b - a for a, b in pairwise(xs))
    found = []
    for w in line:
        if w.i in ids or not any(ch.isdigit() for ch in w.t):
            continue
        num = physical.parse(w.t)
        if not num or num[0] is None:
            continue
        j = min(range(len(xs)), key=lambda k: abs(xs[k] - w.x))
        if j not in known and abs(xs[j] - w.x) < pitch / 2:
            found.append((j, w.i))
    return found


def audit(index, pages, stats, simulate=False):
    """Return a private copy. Hold entire affected rows without adding financial claims."""
    result = deepcopy(index)
    page = {p["number"]: p for p in pages}
    lines = {}
    anchors = {}
    for r in result["rows"]:
        stats.update(rows=1, cells=len(r["cells"]))
        table = result["tables"][r["table"]]
        n = r["page"]
        if n not in lines:
            lines[n] = {w.i: line for line in physical.lines(page[n]) for w in line}
        if r["table"] not in anchors:
            anchors[r["table"]] = headings(table, page[table["header_page"]])
        xs = anchors[r["table"]]
        if not xs:
            continue
        stats.update(annual_rows=1, sparse_rows=int(len(r["cells"]) < len(xs)))
        missing = unclaimed(r, xs, lines[n])
        if missing:
            stats.update(
                withheld_rows=1, unclaimed_tokens=len(missing), retained_cells=len(r["cells"])
            )
            r["unclaimed"] = missing
            for c in r["cells"]:
                if "unclaimed_amount" not in c["review"]:
                    c["review"].append("unclaimed_amount")
            try:
                ledger.lookup(result, r["label"], row_address=r["address"])
            except ValueError:
                pass
            else:
                raise ValueError("Partial row accepted")
        if simulate and len(r["cells"]) > 1:
            for j, removed in enumerate(r["cells"]):
                test = dict(r, cells=r["cells"][:j] + r["cells"][j + 1 :])
                evidence = unclaimed(test, xs, lines[n])
                found = any(
                    col == removed["column"] and i in removed["words"] for col, i in evidence
                )
                stats.update(deletions=1, located=int(found), missed=int(not found))
    return result


def archive(layouts, pdfs, result):
    stats = Counter()
    projection = hashlib.sha256()
    for key, _, h, doc in ledger.reader.load_data(layouts, pdfs):
        raw = (result / "reports" / (key + ".json")).read_bytes()
        projection.update(hashlib.sha256(raw).digest())
        idx = custody.audit(doc, json.loads(raw), h)
        audit(idx, doc["pages"], stats, True)
        stats.update(documents=1)
    return dict(
        stats=stats, projection=projection.hexdigest(), script=ledger.reader.sha(Path(__file__))
    )


def candidates(folder):
    expected = {}
    for f in (DATA / "windows").glob("*.json"):
        study = views.measure.read(f)
        manifest = views.measure.read(HERE.parent / ("instance_" + f.stem) / "inputs.json")
        if ledger.digest(manifest) != study["manifest"]:
            raise ValueError("Manifest changed")
        for key, doc in study["documents"].items():
            if doc["decisions"]:
                h = manifest["sources"][key]["sha256"]
                if key in expected:
                    raise ValueError("Duplicate study key")
                expected[key] = (h, doc["updated"])
    if set(expected) != {f.stem for f in folder.glob("*.json")}:
        raise ValueError("Missing views")
    stats = Counter()
    holds = []
    facts = {}
    repeated = 0
    for key, (h, checksum) in sorted(expected.items()):
        raw = hashlib.sha256()
        batch = []
        for view in views.measure.read(folder / (key + ".json")):
            idx = view["index"]
            raw.update(bytes.fromhex(idx["projection"]))
            stats.update(pages=len(view["pages"]))
            batch.append(
                ledger.digest(
                    dict(
                        pages=[p["number"] for p in view["pages"]],
                        rows=idx["rows"],
                        tables=idx["tables"],
                    )
                )
            )
            out = audit(idx, view["pages"], stats)
            for r in out["rows"]:
                if r.get("unclaimed"):
                    holds.append(
                        dict(
                            source=h,
                            page=r["page"],
                            address=r["address"],
                            columns=[c for c, _ in r["unclaimed"]],
                        )
                    )
        if raw.hexdigest() != checksum:
            raise ValueError("Changed view")
        if h in facts:
            repeated += 1
            if facts[h] != batch:
                raise ValueError("Different financial statements across duplicate files")
        facts[h] = batch
    return dict(
        stats=stats,
        holds=holds,
        distinct=len(facts),
        repeated=repeated,
        evidence=ledger.digest(facts),
        views=ledger.reader.sha(Path(views.__file__)),
        script=ledger.reader.sha(Path(__file__)),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="+", type=Path)
    paths = parser.parse_args().paths
    if len(paths) == 1:
        output = candidates(*paths)
    elif len(paths) == 3:
        output = archive(*paths)
    else:
        parser.error("Supply a private view folder or layouts, PDFs and result")
    print(json.dumps(output, sort_keys=True, indent=2))
