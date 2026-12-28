"""Score printed row occurrences. Resolve label geometry before reading any answers."""

import argparse
import hashlib
import json
from collections import Counter, defaultdict
from decimal import Decimal
from pathlib import Path

import ledger
from arb_locked.prepare import amount
from forensic_issuers.prepare import fingerprint, norm, require

ROOT = Path(__file__).resolve().parents[1]


def inside(word, box):
    left, top, right, bottom = box
    x, y, _ = ledger.point(word)
    return left - 1 <= x <= right + 1 and top - 1 <= y <= bottom + 1


def supported(words, ids, box, value):
    ink = [
        (ledger.point(words[i])[0], words[i]["text"].strip())
        for i in ids
        if words[i]["text"].strip() != "$"
    ]
    if not ink or not all(inside(words[i], box) for i in ids if words[i]["text"].strip() != "$"):
        return False
    try:
        text = "".join(s for _, s in sorted(ink))
        v = amount(text)
        return v is not None and Decimal(v) == Decimal(value)
    except ValueError:
        return False


def locate(labels, words, r, rows, anchors):
    name = norm(r["label"])
    candidates = labels.get(name, [])
    ids = r["label_words"]
    if not ids:
        return None
    if anchors is not None:
        # The primary transfer test has a separately transcribed rectangle for every label.
        hits = [i for i in candidates if all(inside(words[a], anchors[i]) for a in ids)]
    else:
        # Legacy development keys have amount rectangles alone. Locate the
        # label using same-line vertical support. No value comparison here.
        hits = []
        for i in candidates:
            if any(
                y0 - 1 <= ledger.point(words[a])[1] <= y1 + 1
                for a in ids
                for _, y0, _, y1 in rows[i]["boxes"]
                if y1 > y0
            ):
                hits.append(i)
    return hits[0] if len(hits) == 1 else None


def grade(reference, anchors, words, rows):
    periods = reference["years"]
    rr = reference["rows"]
    if anchors is not None:
        require(len(anchors) == len(rr), "Missing label rectangles")
    labels = defaultdict(list)
    for i, r in enumerate(rr):
        labels[norm(r["label"])].append(i)
    c = Counter(
        pages=1,
        rows=len(rr),
        targets=0,
        exact=0,
        negative=0,
        negative_exact=0,
        emitted=0,
        reused=0,
        wrong_value=0,
        wrong_sign=0,
        unsupported=0,
        missing=0,
        repeated=0,
        repeated_exact=0,
        repeated_negative=0,
        repeated_negative_exact=0,
        absent=0,
        claimed_absent=0,
        unknown_label=0,
        unknown_period=0,
        held=0,
        duplicate=0,
    )
    evidence = set()
    by_key = defaultdict(list)
    for r in rows:
        hit = locate(labels, words, r, rr, anchors)
        for cell in r["cells"]:
            c["emitted"] += 1
            for i in cell["words"]:
                c["reused"] += int(i in evidence)
                evidence.add(i)
            if cell["review"]:
                c["held"] += 1
            elif hit is None:
                c["unknown_label"] += 1
            elif cell["year"] not in periods:
                c["unknown_period"] += 1
            else:
                by_key[hit, periods.index(cell["year"])].append(cell)
    for i, r in enumerate(rr):
        repeated = len(labels[norm(r["label"])]) > 1
        for j, (val, box) in enumerate(zip(r["values"], r["boxes"], strict=True)):
            cells = by_key[i, j]
            if val is None:
                c.update(absent=1, claimed_absent=len(cells))
                continue
            neg = Decimal(val) < 0
            c.update(
                targets=1,
                negative=int(neg),
                repeated=int(repeated),
                repeated_negative=int(repeated and neg),
            )
            if not cells:
                c["missing"] += 1
            elif len(cells) > 1:
                c["duplicate"] += 1
                c["additional_claims"] += len(cells) - 1
            else:
                cell = cells[0]
                got = Decimal(cell["value"])
                if got != Decimal(val):
                    if (got < 0) != neg:
                        c["wrong_sign"] += 1
                    else:
                        c["wrong_value"] += 1
                elif not supported(words, cell["words"], box, val):
                    c["unsupported"] += 1
                else:
                    c.update(
                        exact=1,
                        negative_exact=int(neg),
                        repeated_exact=int(repeated),
                        repeated_negative_exact=int(repeated and neg),
                    )
    require(
        c["targets"]
        == sum(
            c[k]
            for k in ("missing", "duplicate", "wrong_sign", "wrong_value", "unsupported", "exact")
        ),
        "Incomplete targets",
    )
    require(
        c["emitted"]
        == c["targets"]
        - c["missing"]
        + sum(
            c[k]
            for k in (
                "additional_claims",
                "claimed_absent",
                "held",
                "unknown_label",
                "unknown_period",
            )
        ),
        "Incomplete claims",
    )
    return c


def evaluate(study, root, layouts, result):
    private = study in ("fresh", "pages", "replication", "parallel", "finalfresh", "finalpages")
    folder = ("instance_" if private else "arb_") + study
    manifest = json.loads((ROOT / folder / "inputs.json").read_bytes())
    key = json.loads((root / "truth.json").read_bytes())
    require(fingerprint(key) == manifest.get("truth", manifest.get("lock")), "Wrong answer key")
    anchors = None
    if private:
        anchors = json.loads((root / "label_boxes.json").read_bytes())
        require(
            fingerprint(anchors) == manifest.get("label_boxes", manifest.get("label_lock"))
            and anchors.keys() == key.keys(),
            "Wrong label evidence",
        )
    receipt = json.loads((result / "receipt.json").read_bytes())
    totals = defaultdict(Counter)
    manifest_seen = set()
    result_hash = hashlib.sha256()
    for name, _, h, doc in ledger.reader.load_data(layouts, root / "pdfs"):
        report = json.loads((result / "reports" / (name + ".json")).read_bytes())
        raw = (result / "index" / (name + ".json")).read_bytes()
        result_hash.update(hashlib.sha256(raw).digest())
        index = json.loads(raw)
        require(index == ledger.build(doc, report, h), "Altered occurrence evidence")
        for page in doc["pages"]:
            pn = page["number"]
            ident = f"{name}@{pn}" if study in ("pages", "parallel", "finalpages") else name
            require(
                ident in key
                and ident not in manifest_seen
                and key[ident]["source_blake3"] == doc["source_blake3"],
                "Source mismatch",
            )
            manifest_seen.add(ident)
            claims = [r for r in index["rows"] if r["page"] == pn]
            stats = grade(key[ident], anchors[ident] if private else None, page["words"], claims)
            totals["total"].update(stats)
            if study in ("pages", "parallel", "finalpages"):
                totals["opening" if pn == 1 else "continuation"].update(stats)
    require(
        key.keys() == manifest_seen and result_hash.hexdigest() == receipt["index"],
        "Run inventory differs",
    )
    return dict(
        study=study,
        reference=fingerprint(key),
        anchors=fingerprint(anchors) if private else None,
        scorer=ledger.reader.sha(Path(__file__)),
        receipt=receipt,
        counts=totals,
    )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "study",
        choices=[
            "fresh",
            "pages",
            "finalfresh",
            "finalpages",
            "replication",
            "parallel",
            "fiscal",
            "hard",
            "repeat",
            "close",
            "locked",
        ],
    )
    for key in ("root", "layouts", "result"):
        p.add_argument(key, type=Path)
    print(json.dumps(evaluate(**vars(p.parse_args())), indent=2, sort_keys=True))
