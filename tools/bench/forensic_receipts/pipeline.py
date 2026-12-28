"""Compose the financial research reader on the pinned Fast records projection."""

import sys
from collections import Counter, defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
BENCH = HERE.parent
sys.path[:0] = [str(BENCH / "forensic_witness"), str(BENCH)]
import cash  # noqa: E402
import omissions  # noqa: E402
import windows  # noqa: E402
from forensic_receipts import census, denomination, held, ownership, residual  # noqa: E402

ledger = cash.ledger
lookup = census.lookup


def policy():
    names = [
        HERE / "pipeline.py",
        HERE / "census.py",
        HERE / "ownership.py",
        HERE / "denomination.py",
        HERE / "residual.py",
        HERE / "held.py",
    ]
    names += [BENCH / "forensic_witness" / (n + ".py") for n in ("binding", "omissions", "windows")]
    return {**windows.trial.sources(), **{p.name: ledger.reader.sha(p) for p in names}}


def index(doc, report, h, stats):
    raw = cash.index(doc, report, h)
    protected = ownership.protect(doc, report, raw, stats)
    visible = census.audit(doc, report, protected, stats)
    visible = residual.audit(doc, report, visible, stats)
    visible = denomination.attach(doc, report, visible, stats)
    return omissions.audit(visible, doc["pages"], stats)


def read(doc, report, h, stats):
    """Produce a checked lookup index for a single view of any document length."""
    ledger.reader.verified(doc, report)
    if report["source_blake3"] != doc["source_blake3"] or report["layout_blake3"] != h:
        raise ValueError("Unbound input")
    chosen = census.revise(doc, report, stats)
    chosen = cash.propose(doc, chosen, stats)
    chosen = held.revise(doc, chosen, stats)
    return chosen, index(doc, chosen, h, stats)


def inventory(idx):
    """One key per signed occurrence. Scope includes the printed row and amount addresses."""
    return Counter(
        (
            r["page"],
            r["address"],
            c["column"],
            tuple(c["words"]),
            c["year"],
            c["value"],
            tuple(c["review"]),
        )
        for r in idx["rows"]
        for c in r["cells"]
    )


def views(doc, report, h):
    """Replay the historical window election with checked lookups on each child."""
    for span, view, proposal, counts in windows.proposals(doc, report):
        idx = index(view, proposal, h, counts)
        yield span, idx, counts


def select(doc, report, h, stats):
    """Return the original and proposed page readings with full-document ambiguity retained."""
    before = census.revise(doc, report, stats)
    base_checked = held.revise(doc, before, stats)
    baseline = index(doc, base_checked, h, stats)
    proposals = list(windows.reconcile(list(views(doc, base_checked, h)), stats))
    usage = Counter(i for span, _, _ in proposals for i in span)
    used = set()
    # Reject an overlap when a downstream table still depends on an old heading.
    children = defaultdict(set)
    for t in before["tables"] + before["withheld"]:
        if t["page"] != t["header_page"]:
            children[t["header_page"]].add(t["page"])
    rows = []
    tables = {}
    unresolved = defaultdict(list)
    for span, idx, counts in proposals:
        if any(usage[k] != 1 or children[k].difference(span) for k in span):
            stats["skipped_overlaps"] += 1
            continue
        used.update(span)
        rows.extend(idx["rows"])
        tables.update(idx["tables"])
        for key, locations in idx.get("unresolved_accounts", {}).items():
            unresolved[key].extend(locations)
        stats.update(counts)
    if not used:
        return baseline, used
    for k, t in baseline["tables"].items():
        if t["page"] not in used:
            tables[k] = t
    rows.extend(r for r in baseline["rows"] if r["page"] not in used)
    for key, locations in baseline.get("unresolved_accounts", {}).items():
        unresolved[key].extend(locations)
    rows.sort(key=lambda r: (r["page"], r["table"], r["row"]))
    combined = dict(
        baseline, rows=rows, tables=tables, unresolved_accounts=dict(unresolved), corroboration=[]
    )
    combined["base_projection"] = combined.pop("projection")
    combined["view_digest"] = ledger.digest(
        [combined["base_projection"], rows, tables, dict(unresolved)]
    )
    stats["selected_pages"] += len(used)
    return combined, used
