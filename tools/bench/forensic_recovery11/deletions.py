"""Remove records after projection, then score discovery from native words alone."""

import hashlib
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

import reader11
from blake3 import blake3

ledger = reader11.ledger
census = reader11.pipeline.census
absent = reader11.absent


def read(p):
    return json.loads(p.read_bytes())


def answer(index, label, addr=None):
    try:
        return reader11.lookup(index, label, row_address=addr)
    except ValueError:
        return None


def one(doc, idx, tally):
    rows = idx["rows"]
    by = defaultdict(list)
    for j, r in enumerate(rows):
        if census.local_annual(idx["tables"][r["table"]]):
            by[r["table"]].append(j)
    paper = {p["number"]: reader11.pipeline.cash.custody.Paper(p) for p in doc["pages"]}
    tb = idx["tables"]
    complete = absent.audit(doc, idx, Counter())
    original = {(z["page"], tuple(z["label_words"])) for z in complete.get("unassigned_rows", [])}
    c = tally["clean"]
    c.update(documents=1, rows=len(rows), tables=len(by), flags=len(original))
    for label in {r["label"] for r in rows}:
        if answer(idx, label):
            c.update(available=1, refused=int(not answer(complete, label)))

    def exercise(indices, kind):
        c = tally[kind]
        drop = set(indices)
        deleted = [rows[j] for j in indices]
        pn = deleted[0]["page"]
        inv = dict(idx, rows=[r for j, r in enumerate(rows) if j not in drop])
        if kind == "schedule":
            inv["tables"] = {k: v for k, v in tb.items() if k != deleted[0]["table"]}
        local = [r for r in inv["rows"] if r["page"] == pn]
        found = {
            (name, tuple(ids)): marks
            for name, ids, marks in absent.scan(paper[pn], local, inv["tables"])
        }
        c.update(edits=1, targets=len(indices))
        for r in deleted:
            key = census.key(r["label"])
            ids = tuple(r["label_words"])
            got = found.pop((key, ids), None)
            c["localized"] += int(bool(got))
            matched = bool(got) and all(s["words"] in got for s in r["cells"])
            c["matched_amount_groups"] += int(matched)
            if not got:
                print(kind, r["page"], r["label"][:65], file=sys.stderr)
        c["other_flags"] += sum((pn, ids) not in original for _, ids in found)
        for label in {r["label"] for r in deleted}:
            remaining = answer(inv, label)
            if not remaining:
                continue
            addr = remaining["row"]["address"]
            # Replay the actual audit and lookup gate whenever the deletion
            # leaves an apparently unique answer on any page.
            after = absent.audit(doc, inv, Counter())
            c.update(
                false_unique=1,
                blocked=int(not answer(after, label)),
                explicit_same=int(answer(after, label, addr) == remaining),
            )

    for group in by.values():
        for j, i in enumerate(group):
            exercise([i], "edge" if j == 0 or j == len(group) - 1 else "interior")
            if j:
                exercise(group[j - 1 : j + 1], "pair")
        exercise(group, "schedule")


def run(roots):
    panels = {}
    for block in roots:
        name, folder = block.split("=", 1)
        base = Path(folder)
        receipts = read(base / "result/receipt.json")
        overall = hashlib.sha256()
        counts = defaultdict(Counter)
        for f in sorted((base / "result/reports").glob("*.json")):
            raw = (base / "layouts" / (f.stem + ".layout.json")).read_bytes()
            report = read(f)
            overall.update(bytes.fromhex(ledger.digest(report)))
            doc = json.loads(raw)
            idx = ledger.build(doc, report, blake3(raw).hexdigest())
            if idx != read(base / "result/index" / f.name):
                if ledger.digest(idx) != ledger.digest(read(base / "result/index" / f.name)):
                    raise ValueError("Changed original index")
            one(doc, idx, counts)
        if overall.hexdigest() != receipts["current"] or name in panels:
            raise ValueError("Input change")
        panels[name] = dict(projection=overall.hexdigest(), counts=counts)
    totals = defaultdict(Counter)
    for p in panels.values():
        for k, v in p["counts"].items():
            totals[k].update(v)
    return dict(
        script=ledger.reader.sha(Path(__file__)),
        policy=reader11.policy(),
        panels=panels,
        totals=totals,
    )


if __name__ == "__main__":
    print(json.dumps(run(sys.argv[1:]), sort_keys=True, indent=2))
