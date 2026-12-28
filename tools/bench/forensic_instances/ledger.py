"""Make separately addressable, signed, source-bound financial records.

The address selects printed evidence, never an occurrence count or the answer.
The checked projection is preserved. A review flag must travel with a lookup.
"""

import hashlib
import json
import os
import re
import sys
import unicodedata
from collections import Counter, defaultdict
from decimal import Decimal, localcontext
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "forensic_arbiter"))
import annual_rows  # noqa: E402
import roll  # noqa: E402
import spans  # noqa: E402
from evidence import bridge  # noqa: E402

reader = bridge.reader


def wire(data):
    return (json.dumps(data, ensure_ascii=False, sort_keys=True, allow_nan=False) + "\n").encode()


def digest(data):
    return hashlib.sha256(wire(data)).hexdigest()


def norm(s):
    return " ".join(unicodedata.normalize("NFKC", s).casefold().split())


def point(word):
    b = word["bbox"]
    return b["x"] + b["w"] / 2, b["y"] + b["h"] / 2, b["h"]


def annual(path):
    years = set(re.findall(r"(?<!\d)[12]\d{3}(?!\d)", " ".join(path)))
    return next(iter(years)) if len(years) == 1 else None


def dates(t, page):
    # Require an independently printed year for every lane. Some tables
    # legitimately repeat a year for several metrics. Keep their full paths.
    years = [annual(path) for path in t["columns"]]
    if not all(years) or len(set(years)) != len(years):
        return (), False
    xs = []
    for y, groups in zip(years, t["header_word_ids"], strict=True):
        matches = [
            point(page["words"][i])[0]
            for g in groups
            for i in g
            if annual([page["words"][i]["text"]]) == y
        ]
        if len(matches) != 1:
            return (), True
        xs.append(matches[0])
    return tuple(years), any(b <= a for a, b in zip(xs, xs[1:], strict=False))


def caption(page, t):
    """The words left of the local period row are useful independent context."""
    if page["number"] != t["header_page"] or not all(t["header_word_ids"]):
        return []
    words = page["words"]
    ids = [g[-1][0] for g in t["header_word_ids"] if g[-1]]
    if len(ids) < 2:
        return []
    pts = [point(words[i]) for i in ids]
    h = median(p[2] for p in pts)
    if max(p[1] for p in pts) - min(p[1] for p in pts) > h:
        return []
    x = min(words[i]["bbox"]["x"] for i in ids)
    y = median(p[1] for p in pts)
    near = [
        i
        for i, w in enumerate(words)
        if w["bbox"]["x"] + w["bbox"]["w"] < x and abs(point(w)[1] - y) <= h / 2
    ]
    return sorted(near, key=lambda i: point(words[i])[0])


def issues(words, labels, ids, j, positions):
    core = [point(words[i]) for i in ids if any(s.isdigit() for s in words[i]["text"])]
    if not core or not labels:
        return ["missing_anchor"]
    x, y, h = (median(g) for g in zip(*core, strict=True))
    reasons = []
    if h <= 0 or not any(a < x and abs(b - y) <= max(h, c) for a, b, c in labels):
        reasons.append("displaced_label")
    if max(abs(y - b) for _, b, _ in core) > h:
        reasons.append("split_digits")
    if any(i != j and abs(v - x) <= abs(positions[j] - x) for i, v in enumerate(positions)):
        reasons.append("displaced_period")
    return reasons


def addresses(doc, report):
    pages = {p["number"]: p for p in doc["pages"]}
    rows = []
    occupied = set()
    address_counts = Counter()
    for t in report["tables"]:
        pn = t["page"]
        page = pages[pn]
        words = page["words"]
        heading = t["header_page"]
        years, bad_dates = dates(t, pages[heading])
        paths = [tuple(map(norm, g)) for g in t["columns"]]
        positions = t["positions"]
        if len(positions) != len(paths) or len(paths) != len(t["header_word_ids"]):
            raise ValueError("Column evidence length mismatch")
        local = caption(page, t)
        for r, row in enumerate(t["rows"]):
            label = row["label_word_ids"]
            ordinal = row["ordinal_word_ids"]
            # Page-local word IDs and their physical positions are stable
            # across different timings and ordering of the projection.
            anchor = sorted(label + ordinal)
            key = digest(
                [
                    doc["source_blake3"],
                    pn,
                    [(i, words[i]["text"], words[i]["bbox"]) for i in anchor],
                ]
            )
            address_counts[key] += 1
            labels = [point(words[i]) for i in label]
            cells = []
            for j, (v, ids, style, path, groups) in enumerate(
                zip(
                    row["values"],
                    row["word_ids"],
                    row["formats"],
                    paths,
                    t["header_word_ids"],
                    strict=True,
                )
            ):
                if v is None:
                    continue
                cid = digest([key, heading, groups])
                flags = issues(words, labels, ids, j, positions)
                if not path or paths.count(path) > 1 or not all(path):
                    flags.append("ambiguous_heading")
                if bad_dates:
                    flags.append("unconfirmed_year")
                if any(words[i].get("origin") != "native" for i in label + ids):
                    flags.append("non_native")
                if any((pn, i) in occupied for i in ids):
                    raise ValueError("A printed amount supports two claims")
                occupied.update((pn, i) for i in ids)
                cells.append(
                    dict(
                        address=cid,
                        column=j,
                        year=years[j] if years else None,
                        words=ids,
                        value=v,
                        style=style,
                        review=flags,
                    )
                )
            if cells:
                rows.append(
                    dict(
                        address=key,
                        page=pn,
                        table=t["id"],
                        row=r,
                        label=row["label"],
                        label_words=label,
                        ordinal_words=ordinal,
                        local_heading_words=local,
                        cells=cells,
                    )
                )
    counts = Counter(c["address"] for row in rows for c in row["cells"])
    for row in rows:
        for cell in row["cells"]:
            if address_counts[row["address"]] != 1 or counts[cell["address"]] != 1:
                cell["review"].append("address_collision")
    return rows


def lookup(ledger, label, *, row_address=None):
    """Require unique row identity. Return its complete upstream review context."""

    def account(s):
        return "".join(c for c in norm(s) if c.isalnum())

    matches = [
        r
        for r in ledger["rows"]
        if account(r["label"]) == account(label)
        and (row_address is None or r["address"] == row_address)
    ]
    if len(matches) != 1:
        raise ValueError("Missing or ambiguous account. Supply a unique printed address.")
    row = matches[0]
    if any(c["review"] for c in row["cells"]):
        raise ValueError("Unresolved printed evidence")
    return dict(
        source=ledger["source_blake3"],
        layout=ledger["layout_blake3"],
        row=row,
        scope=ledger["tables"][row["table"]],
    )


def corroboration(doc, report, rows):
    """Identify a printed sum repeated in another same-page annual schedule.

    This is a consistency diagnostic. It never supplies missing cells, asserts
    equivalence of accounting scopes or changes a number or a review status.
    """
    byid = {(r["table"], r["row"]): r for r in rows if all(not c["review"] for c in r["cells"])}
    pages = {p["number"]: p for p in doc["pages"]}
    copies = defaultdict(list)
    candidates = []
    for t in report["tables"]:
        pn = t["page"]
        years, bad = dates(t, pages[t["header_page"]])
        if bad or len(years) < 2 or t["header_page"] != pn:
            continue

        def vector(row, years=years):
            if None in row["values"]:
                return None
            return tuple(sorted(zip(years, map(Decimal, row["values"]), strict=True)))

        for r, row in enumerate(t["rows"]):
            ref = byid.get((t["id"], r))
            v = vector(row)
            if ref and v and len({x for _, x in v}) > 1:
                copies[(pn, v)].append((t["id"], ref["address"]))
        if len(t["rows"]) < 3:
            continue
        last = vector(t["rows"][-1])
        if last:
            candidates.append((t, last))
    for t, v in candidates:
        pn = t["page"]
        matches = copies[(pn, v)]
        if len(matches) != 2 or len({a for a, _ in matches}) != 2:
            continue
        refs = [byid.get((t["id"], i)) for i in range(len(t["rows"]))]
        if not all(refs):
            continue
        sums = []
        for j, total in enumerate(t["rows"][-1]["values"]):
            parts = []
            absent = 0
            for r in t["rows"][:-1]:
                value = r["values"][j]
                if value is None:
                    raw = reader.bound(pages[pn], r["word_ids"][j]).strip().lstrip("$").strip()
                    if raw not in ("-", "\u2013", "\u2014", "\u2212"):
                        break
                    absent += 1
                else:
                    parts.append(Decimal(value))
            else:
                if len(parts) >= 2:
                    with localcontext() as ctx:
                        ctx.prec = 16 + sum(len(str(d)) for d in parts)
                        sums.append(
                            dict(
                                column=j,
                                omitted_markers=absent,
                                agrees=sum(parts) == Decimal(total),
                            )
                        )
        # A repeated balance by itself cannot establish an addition.
        # Require a full, exact sum in each printed period.
        if len(sums) == len(v) and all(s["agrees"] for s in sums):
            yield dict(
                table=t["id"],
                operand_rows=[r["address"] for r in refs[:-1]],
                total=refs[-1]["address"],
                other=next(key for table, key in matches if table != t["id"]),
                sums=sums,
            )


def build(doc, report, layout_digest):
    if doc["source_blake3"] != report["source_blake3"] or report["layout_blake3"] != layout_digest:
        raise ValueError("Wrong source or layout")
    reader.verified(doc, report)
    rows = addresses(doc, report)
    tables = {
        t["id"]: {
            key: t[key]
            for key in (
                "page",
                "header_page",
                "columns",
                "header_word_ids",
                "review",
                "title",
                "unit",
                "context_word_ids",
            )
        }
        for t in report["tables"]
    }
    pages = {p["number"]: p for p in doc["pages"]}
    previous_bottom = {}
    for t in report["tables"]:
        pn = t["page"]
        page = pages[pn]
        words = page["words"]
        meta = tables[t["id"]]
        if "page_subtotal" in t:
            meta["page_subtotal"] = t["page_subtotal"]
        local = caption(page, t)
        if local:
            meta["period_stub"] = reader.bound(page, local)
        before = previous_bottom.get(pn)
        if before is not None and any(point(words[i])[1] <= before for i in t["context_word_ids"]):
            meta["review"] = [*meta["review"], "context_overlaps_previous_table"]
            meta["prior_context"] = meta["title"]
            meta["title"] = ""
            meta["unit"] = ""
        ends = [point(words[i])[1] for row in t["rows"] for group in row["word_ids"] for i in group]
        if ends:
            previous_bottom[pn] = max(ends)
    if len(tables) != len(report["tables"]):
        raise ValueError("Duplicate table ID")
    return dict(
        source_blake3=report["source_blake3"],
        layout_blake3=layout_digest,
        projection=digest(report),
        rows=rows,
        tables=tables,
        corroboration=list(corroboration(doc, report, rows)),
        limits=report["limits"],
        withheld_count=len(report["withheld"]),
    )


def project(layouts, pdfs, checked, out):
    out.mkdir(mode=0o700)
    revised = out / "reports"
    revised.mkdir()
    index = out / "index"
    index.mkdir()
    stats = Counter()
    before, after, assembled = (hashlib.sha256() for _ in range(3))
    for name, _, h, doc in reader.load_data(layouts, pdfs):
        raw = (checked / (name + ".json")).read_bytes()
        report = json.loads(raw)
        reader.verified(doc, report)
        result = spans.adjust(doc, report, stats)
        result = annual_rows.adjust(doc, result, stats)
        ledger = build(doc, result, h)
        for folder, data in ((revised, wire(result)), (index, wire(ledger))):
            (folder / (name + ".json")).write_bytes(data)
        for hasher, data in [(before, raw), (after, wire(result)), (assembled, wire(ledger))]:
            hasher.update(hashlib.sha256(data).digest())
        stats.update(
            documents=1,
            pages=len(doc["pages"]),
            links=len(ledger["corroboration"]),
            rows=len(ledger["rows"]),
        )
        for r in ledger["rows"]:
            stats.update(cells=len(r["cells"]), held=sum(bool(c["review"]) for c in r["cells"]))
    if stats["documents"] != len(list(checked.glob("*.json"))):
        raise ValueError("Extra records")
    certificate = json.loads((checked.parent / "cert.json").read_bytes())
    if (
        before.hexdigest() != certificate["checked"]
        or stats["documents"] != certificate["stats"]["documents"]
    ):
        raise ValueError("Previous projection digest mismatch")
    report = dict(
        stats=stats,
        prior=before.hexdigest(),
        current=after.hexdigest(),
        index=assembled.hexdigest(),
        code={
            p.name: reader.sha(p)
            for p in (
                Path(__file__),
                Path(spans.__file__),
                Path(annual_rows.__file__),
                Path(roll.__file__),
            )
        },
    )
    (out / "receipt.json").write_bytes(wire(report))
    return report


if __name__ == "__main__":
    import argparse

    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("layouts", "pdfs", "checked", "out"):
        parser.add_argument(key, type=Path)
    print(json.dumps(project(**vars(parser.parse_args())), sort_keys=True))
