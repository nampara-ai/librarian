"""FB-02 pair tests. Run in two processes to keep the historical imports separate."""

import argparse
import hashlib
import json
import sys
from collections import Counter
from copy import deepcopy
from pathlib import Path

import fitz
from blake3 import blake3

CASES = {
    "same",
    "same_caption",
    "same_alias",
    "same_currency",
    "same_small_balances",
    "same_small_grouped",
    "issuer_only",
    "years_only",
    "issuer_and_years",
    "scale_brief",
    "scale_expanded",
    "issuer_no_folio",
    "issuer_bad_folio",
    "bad_close",
    "division_conflict",
}
GOOD = {k for k in CASES if k.startswith("same")}


def pymupdf(path, reader, ledger):
    with fitz.open(path) as pages:
        doc = dict(
            source_blake3=blake3(path.read_bytes()).hexdigest(),
            pages=[
                dict(
                    number=p.number + 1,
                    width=p.rect.width,
                    height=p.rect.height,
                    rules=[],
                    words=[
                        dict(
                            text=t,
                            origin="native",
                            size=11,
                            font="Helvetica",
                            bbox=dict(x=x, y=y, w=r - x, h=b - y),
                        )
                        for x, y, r, b, t, *_ in p.get_text("words")
                    ],
                )
                for p in pages
            ],
        )
    h = blake3(ledger.wire(doc)).hexdigest()
    rep = reader.project(doc, complete_paths=True)
    rep.update(source_blake3=doc["source_blake3"], layout_blake3=h, mode="experimental")
    return doc, h, rep


def run(controls, native, baseline=None):
    tools = baseline / "tools/bench" if baseline else Path(__file__).resolve().parent.parent
    sys.path[:0] = [str(tools / "forensic_witness"), str(tools)]
    import cash
    import omissions

    if not baseline:
        from forensic_receipts import pipeline
    ledger = cash.ledger
    cases = {}
    totals = {arm: Counter() for arm in ("direct", "native")}
    for key in sorted(CASES):
        path = controls / "idtest/observed" / (key + ".pdf")
        source = blake3(path.read_bytes()).hexdigest()
        tag = key.replace("_", "")
        raw = (native / "layouts" / (tag + ".layout.json")).read_bytes()
        report = json.loads((native / "result/reports" / (tag + ".json")).read_bytes())
        cases[key] = dict(source=source, valid=key in GOOD)
        for arm, (doc, h, rep) in [
            ("direct", pymupdf(path, ledger.reader, ledger)),
            ("native", (json.loads(raw), blake3(raw).hexdigest(), report)),
        ]:
            if (
                source != doc["source_blake3"]
                or source != rep["source_blake3"]
                or h != rep["layout_blake3"]
            ):
                raise ValueError("Layout mismatch")
            counts = Counter()
            chosen = cash.propose(doc, rep, counts)
            if baseline:
                idx = omissions.audit(cash.index(doc, chosen, h), doc["pages"], Counter())
                lookup = ledger.lookup
            else:
                idx, _ = pipeline.select(doc, rep, h, Counter())
                lookup = pipeline.lookup
            released = 0
            for r in idx["rows"]:
                if r["page"] != 2:
                    continue
                try:
                    row = lookup(idx, r["label"], row_address=r["address"])["row"]
                except ValueError:
                    continue
                if row != r or [c["year"] for c in row["cells"]] != ["2025", "2024", "2023"]:
                    raise ValueError("Changed row or year")
                released += len(row["cells"])
            if released not in (0, 15):
                raise ValueError("Partial continuation")
            accepted = bool(released)
            totals[arm].update(
                valid_accepted=int(accepted and key in GOOD),
                invalid_accepted=int(accepted and key not in GOOD),
                valid=int(key in GOOD),
                invalid=int(key not in GOOD),
            )
            cases[key][arm] = dict(released=released, reasons=dict(counts), layout=h)
            if not baseline and accepted:
                t = chosen["tables"][-1]
                if not t["title"] or not t["context_word_ids"]:
                    raise ValueError("Missing continuation evidence")
                for field in ("caption_link", "context_word_ids", "title"):
                    edited = deepcopy(chosen)
                    edited["tables"][-1][field] = type(t[field])()
                    try:
                        pipeline.index(doc, edited, h, Counter())
                    except ValueError:
                        totals[arm]["tamper_rejected"] += 1
                    else:
                        raise ValueError("Lost context released")
    return dict(
        cases=cases,
        totals=totals,
        reader=ledger.reader.sha(Path(cash.__file__)),
        script=hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
    )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--controls", type=Path, required=True)
    cli.add_argument("--native", type=Path, required=True)
    cli.add_argument("--baseline", type=Path)
    print(json.dumps(run(**vars(cli.parse_args())), sort_keys=True, indent=2))
