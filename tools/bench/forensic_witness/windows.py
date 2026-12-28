"""Try source-bound child ledgers on all eligible full-report pages before consulting reference keys."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from pathlib import Path

import cash
import context
import measure
import score
import trial

ledger = cash.ledger
reader = ledger.reader


def proposals(doc, report):
    """Keep the original document address space and exclude cross-window dependencies."""
    h = report["layout_blake3"]
    bypage = defaultdict(list)
    held = defaultdict(list)
    for t in report["tables"]:
        bypage[t["page"]].append(t)
    for t in report["withheld"]:
        held[t["page"]].append(t)
    pages = {p["number"]: p for p in doc["pages"]}
    excluded = {n for n, _ in report["limits"]}
    for n in pages:
        for span in ((n, n + 1), (n,)):
            if not all(j in pages and j not in excluded for j in span):
                continue
            if len(span) == 2:
                if not held[span[-1]] or not (bypage[n] or held[n]):
                    continue
            elif not (len(held[n]) == 1 and not bypage[n] or len(bypage[n]) == 1 and not held[n]):
                continue
            opened = [t for j in span for t in bypage[j]]
            closed = [t for j in span for t in held[j]]
            if any(t["header_page"] not in span for t in opened + closed):
                continue
            view = dict(source_blake3=doc["source_blake3"], pages=[pages[j] for j in span])
            baseline = dict(
                source_blake3=view["source_blake3"],
                layout_blake3=h,
                mode=report["mode"],
                limits=[],
                tables=opened,
                withheld=closed,
            )
            stats = Counter()
            decision = cash.propose(view, baseline, stats)
            if decision is baseline:
                continue
            yield span, view, decision, stats


def windows(doc, report, h):
    for span, view, decision, stats in proposals(doc, report):
        yield span, cash.index(view, decision, h), stats


def reconcile(outcomes, stats):
    """Collapse overlapping proposals solely on exact agreement of the common page."""

    def facts(view, page):
        return sorted(
            ledger.digest(
                dict(
                    address=row["address"],
                    label=row["label"],
                    cells=row["cells"],
                    unit=view["tables"][row["table"]]["unit"],
                    heading=view["tables"][row["table"]]["columns"],
                )
            )
            for row in view["rows"]
            if row["page"] == page
        )

    for span, view, checks in outcomes:
        if len(span) == 1:
            enclosing = [
                other for group, other, _ in outcomes if len(group) > 1 and span[0] in group
            ]
            if len(enclosing) == 1 and facts(view, span[0]) == facts(enclosing[0], span[0]):
                stats["agreed_overlaps"] += 1
                continue
        yield span, view, checks


def run(study, root, folder):
    src = trial.sources()
    manifest, answers, anchors = measure.keys(study, root)
    stats = Counter()
    grades = defaultdict(Counter)
    docs = {}
    seen = set()
    binary = None
    for name, spec in manifest["sources"].items():
        score.require(
            reader.sha(folder / "pdfs" / (name + ".pdf")) == spec["sha256"], "Source changed"
        )
        _, h, doc = context.read_one(folder, name)
        report = measure.read(folder / (name + ".report"))
        receipt = measure.read(folder / (name + ".receipt"))
        index = ledger.build(doc, report, h)
        score.require(
            ledger.digest(report) == receipt["projection"]
            and ledger.digest(index) == receipt["index"]
            and receipt["reader"] == reader.sha(Path(context.__file__)),
            "Unverified extraction",
        )
        if binary is None:
            binary = receipt["inputs"]
        score.require(binary == receipt["inputs"], "Mixed projections")
        stats.update(
            documents=1, pages=receipt["pages"], words=receipt["words"], limits=receipt["limits"]
        )
        outcomes = list(windows(doc, report, h))
        outcomes = list(reconcile(outcomes, stats))
        usage = Counter(n for span, _, _ in outcomes for n in span)
        baseline = defaultdict(list)
        for r in index["rows"]:
            baseline[r["page"]].append(r)
        updated = {}
        batch = Counter()
        raw = hashlib.sha256()
        for span, ledger_view, audit in outcomes:
            if any(usage[pn] != 1 for pn in span):
                stats["ambiguous_windows"] += 1
                continue
            raw.update(bytes.fromhex(ledger_view["projection"]))
            for pn in span:
                updated[pn] = [r for r in ledger_view["rows"] if r["page"] == pn]
            batch.update(audit)
        stats.update(batch)
        stats["proposed_pages"] += len(updated)
        docs[name] = dict(
            first=receipt["projection"],
            updated=raw.hexdigest(),
            pages=receipt["pages"],
            decisions=batch,
        )
        # Use page numbers from the reference exclusively after all decisions.
        targets = (
            [name]
            if name in answers
            else [name + "@" + str(i + 1) for i in range(len(spec["panels"]))]
        )
        pages = {p["number"]: p for p in doc["pages"]}
        for off, key in enumerate(targets):
            n = spec["page"] + off
            score.require(key not in seen, "Duplicate target")
            seen.add(key)
            stats["proposed_marked_pages"] += int(n in updated)
            group = "opening" if off == 0 else "continuation"
            prior = score.grade(answers[key], anchors[key], pages[n]["words"], baseline[n])
            now = score.grade(
                answers[key], anchors[key], pages[n]["words"], updated.get(n, baseline[n])
            )
            grades["prior_" + group].update(prior)
            grades["candidate_" + group].update(now)
            stats["pages_lost"] += int(now["exact"] < prior["exact"])
        print(name, receipt["pages"], sorted(updated), flush=True)
    score.require(seen == answers.keys() and src == trial.sources(), "Input changes")
    return dict(
        study=study,
        counts=grades,
        stats=stats,
        documents=docs,
        code=src,
        upstream=binary,
        manifest=ledger.digest(manifest),
        script=reader.sha(Path(__file__)),
        reader=reader.sha(Path(context.__file__)),
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("study")
    for k in ("root", "folder", "output"):
        parser.add_argument(k, type=Path)
    a = parser.parse_args()
    data = run(a.study, a.root, a.folder)
    with a.output.open("x") as f:
        f.write(json.dumps(data, sort_keys=True, indent=2) + "\n")
