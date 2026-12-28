"""Private diagnostic export of statement geometry, arithmetic and repeats.

One verified Librarian layout directory per invocation. Input and output can
contain sensitive data. Use a private output directory outside this checkout.
"""

import argparse
import hashlib
import json
import os
import subprocess
import time
import unicodedata
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import arithmetic
import physical
import rulings
from blake3 import blake3


def norm(s):
    return " ".join(unicodedata.normalize("NFC", s).casefold().split())


def scope(t):
    return norm(physical.CONT.sub("", t["title"])).strip(" |,.-()"), norm(t["unit"])


def named(t):
    title, unit = scope(t)
    parts = [
        s.strip() for s in title.split("|") if s.strip() and s.strip() not in unit.split(" | ")
    ]
    return any(any(x.isalpha() for x in s) for s in parts)


def inherit(t, prev):
    if not prev or any(t["columns"]) or not physical.CONT.search(t["title"]):
        return
    if (
        not named(t)
        or prev["page"] + 1 != t["page"]
        or prev["header_page"] != prev["page"]
        or {"repeated_heading", "reread_support"} & set(prev["review"])
    ):
        return
    if scope(t) != scope(prev) or not all(prev["columns"]):
        return
    if len(t["positions"]) != len(prev["positions"]):
        return
    widths = [b - a for a, b in zip(prev["positions"], prev["positions"][1:], strict=False)]
    if not widths or any(
        abs(a - b) > min(widths) * 0.12
        for a, b in zip(t["positions"], prev["positions"], strict=True)
    ):
        return
    t["columns"] = prev["columns"]
    t["header_word_ids"] = prev["header_word_ids"]
    t["header_page"] = prev["header_page"]
    t["review"].append("carried_header")


def repeats(tables):
    seen = defaultdict(list)
    for t in tables:
        title, unit = scope(t)
        # Without context, an identical stub on a different page can refer
        # to a different business. Do not join unnamed reports.
        if (
            not named(t)
            or "carried_header" in t["review"]
            or "reread_support" in t["review"]
            or "reread_values" in t["review"]
        ):
            continue
        for r, row in enumerate(t["rows"]):
            for j, v in enumerate(row["values"]):
                path = tuple(map(norm, t["columns"][j]))
                if v is None or not path or not all(path):
                    continue
                k = (title, unit, norm(row["prefix"]), norm(row["label"]), path, row["formats"][j])
                seen[k].append((t["page"], [t["id"], r, j], Decimal(v)))
    for items in seen.values():
        if len({p for p, _, _ in items}) < 2:
            continue
        counts = Counter(p for p, _, _ in items)
        if max(counts.values()) > 1:
            status = "ambiguous"
        else:
            status = "match" if len({v for _, _, v in items}) == 1 else "conflict"
        yield dict(kind="repeat", status=status, cells=[c for _, c, _ in items])


def project(doc, *, complete_paths=False, extract=physical.extract):
    tables = []
    previous = None
    gaps = []
    for p in doc["pages"]:
        batch, err = extract(p)
        if err:
            gaps.append([p["number"], err])
        for i, t in enumerate(batch):
            t["id"] = f"p{p['number']}-s{i + 1}"
            if not i:
                inherit(t, previous)
            if not all(t["columns"]):
                t["review"].append("incomplete_heading")
            if len(set(tuple(map(norm, v)) for v in t["columns"])) != len(t["columns"]):
                t["review"].append("repeated_heading")
            if len(set(norm(r["label"]) for r in t["rows"])) != len(t["rows"]):
                t["review"].append("repeated_stub")
            support = t["context_word_ids"] + [
                i for row in t["rows"] for i in row["label_word_ids"] + row["ordinal_word_ids"]
            ]
            if t["header_page"] == t["page"]:
                support.extend(
                    i for levels in t["header_word_ids"] for group in levels for i in group
                )
            flags = sorted({j for j in support if p["words"][j].get("reread")})
            if flags:
                t["reread_support_ids"] = flags
                t["review"].append("reread_support")
            marked = set()
            for r, row in enumerate(t["rows"]):
                for c, ii in enumerate(row["word_ids"]):
                    if any(p["words"][i].get("reread") for i in ii):
                        marked.add((r, c))
            if marked:
                t["review"].append("reread_values")
                t["reread_cells"] = sorted(marked)
        previous = batch[0] if len(batch) == 1 else None
        tables.extend(batch)
    # Resolve the evidence inventory before comparing disclosures. No
    # withheld cell can serve as corroboration for an exported assertion.
    withheld = []
    if complete_paths:
        held_flags = {"incomplete_heading", "repeated_heading"}
        withheld = [t for t in tables if held_flags.intersection(t["review"])]
        tables = [t for t in tables if not held_flags.intersection(t["review"])]
    evidence = list(repeats(tables))
    for t in tables:
        if {
            "unassigned_operand",
            "reread_support",
            "reread_values",
            "incomplete_heading",
            "repeated_heading",
        } & set(t["review"]):
            evidence.append(
                dict(
                    kind="arithmetic_scope",
                    status="ambiguous",
                    reason="review_held",
                    table=t["id"],
                    cells=[],
                )
            )
            continue
        for check in arithmetic.check(t):
            if "witness" in check:
                check["witness"] = [t["id"], *check["witness"]]
            check["cells"] = [[t["id"], *c] for c in check["cells"]]
            if "intersection" in check:
                check["intersection"] = [t["id"], *check["intersection"]]
            evidence.append(check)
    conflicts = {addr[0] for c in evidence if c["status"] == "conflict" for addr in c["cells"]}
    for t in tables:
        if t["id"] in conflicts:
            t["review"].append("disagreement")
    result = dict(tables=tables, checks=evidence, limits=gaps)
    if complete_paths:
        result.update(withheld=withheld, policy="unique_complete_column_paths")
    return result


def declared(report):
    # Preserve all declared assignments. No choices by answer, location,
    # most complete row, or requested financial category.
    tables = []
    for t in report["tables"]:
        paths = {v["col"]: v["path"] for v in t["columns"]}
        rows = []
        use = sorted(
            {
                f["col"]
                for row in t["records"]
                for f in row["figures"]
                if row["label_col"] is None or f["col"] > row["label_col"]
            }
        )
        for row in t["records"]:
            cells = {c["col"]: c for c in row["cells"]}
            stub = cells.get(row["label_col"], {})
            figs = {
                f["col"]: f
                for f in row["figures"]
                if row["label_col"] is None or f["col"] > row["label_col"]
            }
            if not figs:
                continue
            rows.append(
                dict(
                    label=stub.get("text", ""),
                    label_word_ids=stub.get("words", []),
                    values=[figs.get(j, {}).get("decimal") for j in use],
                    formats=[figs[j].get("symbol") or "amount" if j in figs else None for j in use],
                    word_ids=[
                        [k for u in figs[j]["parts"] for k in cells[u].get("words", [])]
                        if j in figs
                        else []
                        for j in use
                    ],
                )
            )
        if rows:
            tables.append(
                dict(
                    id=t["element"],
                    page=t["page"],
                    columns=[paths[j] for j in use],
                    rows=rows,
                    title="",
                    unit="",
                    review=t["review"],
                )
            )
    return dict(tables=tables, checks=[], limits=[])


def bound(page, ii):
    if any(type(i) is not int or not 0 <= i < len(page["words"]) for i in ii):
        raise ValueError("Invalid source address")
    return " ".join(page["words"][i]["text"].strip() for i in ii)


def verified(doc, out):
    pages = {p["number"]: p for p in doc["pages"]}
    if len(pages) != len(doc["pages"]):
        raise ValueError("Duplicate page")
    used = set()
    for t in out["tables"] + out.get("withheld", []):
        page = pages[t["page"]]
        if "header_word_ids" in t:
            bound(page, t["context_word_ids"])
            for ii in t["held_word_ids"]:
                bound(page, ii)
        for row in t["rows"]:
            if "header_word_ids" in t and (
                bound(page, row["label_word_ids"]) != row["label"]
                or bound(page, row["ordinal_word_ids"]) != row["prefix"]
            ):
                raise ValueError("Untraceable stub")
            for v, ii, style in zip(row["values"], row["word_ids"], row["formats"], strict=True):
                if v is None:
                    continue
                if not ii:
                    raise ValueError("Missing source words")
                for i in ii:
                    key = (t["page"], i)
                    if key in used or not 0 <= i < len(page["words"]):
                        raise ValueError("Duplicate or untraceable figure")
                    used.add(key)
                if "header_word_ids" in t:
                    raw = "".join(page["words"][i]["text"].strip() for i in ii)
                    if physical.parse(raw) != (v, style):
                        raise ValueError("Printed sign or amount changed")
        if "header_word_ids" not in t:
            continue
        src = pages[t["header_page"]]
        for path, ii in zip(t["columns"], t["header_word_ids"], strict=True):
            if [bound(src, group) for group in ii] != path:
                raise ValueError("Untraceable heading")
    return len(used)


def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def load_data(layouts, pdfs):
    items = {}
    for raw in (layouts / "librarian-parse.jsonl").read_text().splitlines():
        event = json.loads(raw)
        name = Path(event["name"]).name
        if name.lower().endswith(".pdf"):
            name = name[:-4]
        res = event["result"]
        if (
            name in items
            or event["status"] != "parsed"
            or res.get("note")
            or res["attempts"] != 1
            or res.get("already_parsed")
            or res["ocr_pages"]
            or res["structure_pages"]
        ):
            raise ValueError("Need one fresh native parse per source")
        items[name] = res
    if (
        not items
        or set(items) != {p.stem for p in pdfs.glob("*.pdf")}
        or {s + ".layout.json" for s in items} != {p.name for p in layouts.glob("*.layout.json")}
    ):
        raise ValueError("Unexpected input inventory")
    for name, res in sorted(items.items()):
        file = layouts / (name + ".layout.json")
        raw = file.read_bytes()
        doc = json.loads(raw)
        src = blake3((pdfs / (name + ".pdf")).read_bytes()).hexdigest()
        stats = doc["document"]["stats"]
        if (
            src != res["source_blake3"]
            or src != doc["source_blake3"]
            or blake3(raw).hexdigest() != res["layout_blake3"]
            or len(doc["pages"]) != res["pages"]
            or stats["duplicated_words"]
            or stats["unassigned_words"]
            or stats["chars_in"] - stats["hyphens_removed"] != stats["chars_out"]
        ):
            raise ValueError("Layout, source or word accounting mismatch")
        yield name, file, res["layout_blake3"], doc


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("layouts", type=Path)
    parser.add_argument("pdfs", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument(
        "--declared", type=Path, help="Compare default records via the given executable"
    )
    parser.add_argument(
        "--complete-paths",
        action="store_true",
        help="Keep tables with incomplete or repeated column paths in a separate review inventory",
    )
    args = parser.parse_args()
    if args.declared and args.complete_paths:
        parser.error("Apply the path policy to experimental tables only")
    os.umask(0o077)
    args.out.mkdir(parents=True)
    digest = hashlib.sha256()
    emitted = hashlib.sha256()
    binary = sha(args.declared) if args.declared else None
    totals = Counter()
    started = time.perf_counter()
    cpu = time.process_time()
    core = 0.0
    for name, file, h, doc in load_data(args.layouts, args.pdfs):
        digest.update(bytes.fromhex(h))
        start = time.perf_counter()
        if binary:
            data = json.loads(
                subprocess.check_output(
                    [args.declared.resolve(), "records", file, "--expect-layout", h], timeout=60
                )
            )
            if data["source_blake3"] != doc["source_blake3"] or data["layout_blake3"] != h:
                raise ValueError("Default report mismatch")
            result = declared(data)
        else:
            result = project(doc, complete_paths=args.complete_paths)
        core += time.perf_counter() - start
        result.update(
            source_blake3=doc["source_blake3"],
            layout_blake3=h,
            mode="declared" if binary else "experimental",
        )
        words = verified(doc, result)
        totals.update(
            documents=1,
            pages=len(doc["pages"]),
            tables=len(result["tables"]),
            words=words,
            limits=len(result["limits"]),
            figures=sum(
                v is not None for t in result["tables"] for r in t["rows"] for v in r["values"]
            ),
        )
        if args.complete_paths:
            totals.update(
                withheld_tables=len(result["withheld"]),
                withheld_figures=sum(
                    v is not None
                    for t in result["withheld"]
                    for r in t["rows"]
                    for v in r["values"]
                ),
            )
        totals.update(c["kind"] + "_" + c["status"] for c in result["checks"])
        encoded = (json.dumps(result, ensure_ascii=False, sort_keys=True) + "\n").encode()
        (args.out / (name + ".json")).write_bytes(encoded)
        emitted.update(hashlib.sha256(encoded).digest())
    if binary and sha(args.declared) != binary:
        raise ValueError("Reader changed")
    print(
        json.dumps(
            dict(
                complete_paths=args.complete_paths,
                executable=binary,
                totals=totals,
                layout_set=digest.hexdigest(),
                output_set=emitted.hexdigest(),
                tools={
                    f.name: sha(f)
                    for f in map(
                        Path, (__file__, physical.__file__, arithmetic.__file__, rulings.__file__)
                    )
                },
                elapsed_s=time.perf_counter() - started,
                reader_s=core,
                python_cpu_s=time.process_time() - cpu,
            ),
            indent=2,
            sort_keys=True,
        )
    )


if __name__ == "__main__":
    main()
